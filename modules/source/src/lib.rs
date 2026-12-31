//! The values of the data historian, as the service `historian.source`. The crate `historian-data` describes it.
//!
//! A service has one provider, so every kind of source belongs in this module: a plant that does not exist, with
//! calculated values since 2020, and a Postgres database with the tables of the crate `historian-postgres`. The user
//! chooses on the module's page in the shell's window with options.
//!
//! A thread finds the values, since that can take a while. Requests wait in line there.
#![forbid(unsafe_code)]

mod keychain;
mod postgres;
mod reduce;
mod settings;
mod simulation;
mod worker;

use std::collections::HashMap;
use std::sync::Arc;

use historian_data::{Message, SERVICE, TAGS, VALUES, ValuesRequest};
use modshell_sdk::egui::{CentralPanel, ScrollArea, Ui};
use modshell_sdk::{Host, Reply, ServiceError, StateError, UiModule, export_module};
use serde::{Deserialize, Serialize};

use crate::keychain::{Keychain, SystemKeychain};
use crate::settings::{Choice, Page, Settings};
use crate::worker::{Connection, News, Subject, Worker};

const PAGE: &str = "source.settings";
/// Version of the saved state. A later one may look different.
const STATE_VERSION: u32 = 1;

struct Source {
    settings: Settings,
    keychain: Arc<dyn Keychain>,
    page: Page,
    worker: Option<Worker>,
    /// How the connection is. `None` if there is none to be had.
    connection: Option<Connection>,
    /// Requests that the worker has not answered yet, by number.
    waiting: HashMap<u64, Reply>,
    /// How many requests there were.
    count: u64,
}

/// What is saved.
impl Default for Source {
    fn default() -> Self {
        Self::new(Arc::new(SystemKeychain))
    }
}

#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    settings: Settings,
}

impl UiModule for Source {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if panel_id != PAGE {
            ui.label(format!("The source module has no panel {panel_id:?}."));
            return;
        }
        let choice = CentralPanel::default().show(ui, |ui| {
            let connection = self.connection.as_ref();
            let area = ScrollArea::vertical().auto_shrink(false);
            area.show(ui, |ui| self.page.show(ui, &self.settings, connection))
                .inner
        });
        if let Some(choice) = choice.inner {
            self.change(choice, host);
        }
    }

    fn request(&mut self, _service: &str, method: &str, request: &[u8], reply: Reply, host: &Host) {
        match method {
            TAGS => self.start(Subject::Tags, reply, host),
            VALUES => match ValuesRequest::decode(request) {
                Ok(request) => self.start(Subject::Values(request), reply, host),
                Err(error) => reply.send(Err(ServiceError::new(error))),
            },
            _ => reply.send(Err(ServiceError::new(format!(
                "no method {SERVICE}/{method}"
            )))),
        }
    }

    fn woken(&mut self, host: &Host) {
        while let Some(worker) = &self.worker {
            match worker.next() {
                Ok(Some(News::Answer(number, answer))) => {
                    if let Some(reply) = self.waiting.remove(&number) {
                        reply.send(answer.map_err(ServiceError::new));
                    }
                }
                Ok(Some(News::Connection(connection))) => self.follow(connection, host),
                Ok(None) => return,
                Err(_) => {
                    // The thread has panicked. Those who wait get an error, and the next request starts another one.
                    self.worker = None;
                    self.waiting.clear();
                }
            }
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        let state = State {
            version: STATE_VERSION,
            settings: self.settings.clone(),
        };
        // Can't fail for these types. An empty result would leave the old state in place.
        serde_json::to_vec(&state).unwrap_or_default()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        let state: State = serde_json::from_slice(state).map_err(StateError::new)?;
        if state.version != STATE_VERSION {
            let reason = format!("it has the unknown version {}", state.version);
            return Err(StateError::new(reason));
        }
        self.settings = state.settings;
        Ok(())
    }
}

impl Source {
    fn new(keychain: Arc<dyn Keychain>) -> Self {
        Self {
            settings: Settings::default(),
            keychain,
            page: Page::default(),
            worker: None,
            connection: None,
            waiting: HashMap::new(),
            count: 0,
        }
    }

    fn start(&mut self, subject: Subject, reply: Reply, host: &Host) {
        self.count += 1;
        let number = self.count;
        self.waiting.insert(number, reply);
        self.worker(None, host).ask(number, subject);
    }

    fn worker(&mut self, password: Option<String>, host: &Host) -> &Worker {
        self.worker.get_or_insert_with(|| {
            let host = host.clone();
            let wake = move || host.request_repaint();
            Worker::new(&self.settings, password, Arc::clone(&self.keychain), wake)
        })
    }

    /// Takes the values from somewhere else. Those who wait get an error, and ask again since the service has changed.
    fn change(&mut self, choice: Choice, host: &Host) {
        self.settings = choice.settings;
        self.worker = None;
        self.waiting.clear();
        self.connection = None;
        say(host, "");
        self.worker(choice.password, host);
        // Fails only if nobody uses the service.
        let _ = host.service_changed(SERVICE);
    }

    fn follow(&mut self, connection: Connection, host: &Host) {
        match &connection {
            Connection::Connecting => {}
            Connection::Connected { .. } => {
                if matches!(self.connection, Some(Connection::Missing { .. })) {
                    say(host, "");
                    // Whoever has asked meanwhile got an error.
                    let _ = host.service_changed(SERVICE);
                }
            }
            Connection::Missing { tries_again, .. } => {
                say(host, &format!("Historian: {connection}"));
                if !tries_again {
                    // Only other settings can help. Without the page, the user still sees the status line.
                    let _ = host.show_panel(PAGE);
                }
            }
        }
        self.connection = Some(connection);
    }
}

/// Without the status line, the settings page still says it.
fn say(host: &Host, text: &str) {
    let _ = host.set_status(text);
}

export_module!(Source);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
