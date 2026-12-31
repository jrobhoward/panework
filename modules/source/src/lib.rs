//! The values of the data historian, as the service `historian.source`. The crate `historian-data` describes it.
//!
//! A service has one provider, so every kind of source belongs in this module. So far there is one: a plant that does not
//! exist, with calculated values since 2020.
//!
//! Values are calculated and reduced on a thread, since a long time range takes a while. Requests wait in line there.
#![forbid(unsafe_code)]

mod reduce;
mod simulation;

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use historian_data::{Message, SERVICE, TAGS, TagList, Time, VALUES, Values, ValuesRequest};
use modshell_sdk::egui::Ui;
use modshell_sdk::{Host, Reply, ServiceError, UiModule, export_module};

use crate::simulation::Simulation;

#[derive(Default)]
struct Source {
    worker: Option<Worker>,
    /// Requests that the worker has not answered yet, by number.
    waiting: HashMap<u64, Reply>,
    /// How many requests there were.
    count: u64,
}

/// The other end is a thread, which ends when this is dropped.
struct Worker {
    jobs: Sender<(u64, ValuesRequest)>,
    answers: Receiver<(u64, Vec<u8>)>,
}

impl UiModule for Source {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, _host: &Host) {
        ui.label(format!("The source module has no panel {panel_id:?}."));
    }

    fn request(&mut self, _service: &str, method: &str, request: &[u8], reply: Reply, host: &Host) {
        match method {
            TAGS => {
                let tags = Simulation::new().tags();
                reply.send(Ok(TagList { tags }.encode()));
            }
            VALUES => match ValuesRequest::decode(request) {
                Ok(request) => self.start(request, reply, host),
                Err(error) => reply.send(Err(ServiceError::new(error))),
            },
            _ => reply.send(Err(ServiceError::new(format!(
                "no method {SERVICE}/{method}"
            )))),
        }
    }

    fn woken(&mut self, _host: &Host) {
        let Some(worker) = &self.worker else {
            return;
        };
        loop {
            match worker.answers.try_recv() {
                Ok((number, answer)) => {
                    if let Some(reply) = self.waiting.remove(&number) {
                        reply.send(Ok(answer));
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        // The thread has panicked. Those who wait get an error, and the next request starts another one.
        self.worker = None;
        self.waiting.clear();
    }
}

impl Source {
    fn start(&mut self, request: ValuesRequest, reply: Reply, host: &Host) {
        self.count += 1;
        let worker = self.worker.get_or_insert_with(|| Worker::new(host.clone()));
        self.waiting.insert(self.count, reply);
        // Fails if the thread has just panicked. `woken` hears of that, and cleans up.
        let _ = worker.jobs.send((self.count, request));
    }
}

impl Worker {
    fn new(host: Host) -> Self {
        let (jobs, next_jobs) = mpsc::channel();
        let (done, answers) = mpsc::channel();
        thread::spawn(move || {
            // Dropped last, after the channel.
            let _end = WakeAtEnd(host.clone());
            work(&next_jobs, done, &host);
        });
        Self { jobs, answers }
    }
}

/// Calls the module when the thread ends, also after a panic.
struct WakeAtEnd(Host);

impl Drop for WakeAtEnd {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

/// Answers requests until there can't be more.
fn work(jobs: &Receiver<(u64, ValuesRequest)>, done: Sender<(u64, Vec<u8>)>, host: &Host) {
    let simulation = Simulation::new();
    while let Ok((number, request)) = jobs.recv() {
        let points = usize::try_from(request.points).unwrap_or(1).max(1);
        let range = (request.from, request.to);
        let tags = request.tags.iter();
        let series = tags.map(|tag| simulation.series(tag, range, points, now()));
        let values = Values {
            series: series.collect(),
        };
        if done.send((number, values.encode())).is_err() {
            return;
        }
        host.request_repaint();
    }
}

fn now() -> Time {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let micros = since.map(|since| since.as_micros()).unwrap_or_default();
    Time::try_from(micros).unwrap_or_default()
}

export_module!(Source);
