//! The alarms of a node of bulkhead. In its example `scada`, the app `control` raises them.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use historian_data::{Alarm, AlarmList, AlarmState, Time};
use serde::Deserialize;

use crate::bulkhead::{Node, Settings};

/// The time from one look at the alarms to the next.
const PERIOD: Duration = Duration::from_secs(1);

/// What the thread tells the module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum News {
    /// All alarms, or why they are not known. Only if that has changed.
    Alarms(Result<AlarmList, String>),
    /// Whether the alarm of the request with this number is acknowledged now, or why not.
    Acknowledged(u64, Result<(), String>),
}

/// Watches the alarms of a node on a thread of its own, which ends some time after this is dropped.
#[derive(Debug)]
pub(crate) struct Watch {
    news: Receiver<News>,
    names: Sender<(u64, String)>,
}

impl Watch {
    /// Calls `wake` on the thread whenever there is something new.
    pub(crate) fn new(settings: &Settings, wake: impl Fn() + Send + 'static) -> Self {
        let (sender, news) = mpsc::channel();
        let (names, next_names) = mpsc::channel();
        let node = Node::new(settings);
        thread::spawn(move || {
            let tell = |news| {
                // Fails only if nobody wants the news any more.
                let _ = sender.send(news);
                wake();
            };
            watch(&node, &next_names, tell);
        });
        Self { news, names }
    }

    /// The next news, if there are any.
    pub(crate) fn next(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    /// Acknowledges the alarm with this name.
    pub(crate) fn acknowledge(&self, number: u64, name: String) {
        // The thread goes on as long as this exists.
        let _ = self.names.send((number, name));
    }
}

/// Goes on until the other end of `names` is dropped.
fn watch(node: &Result<Node, String>, names: &Receiver<(u64, String)>, tell: impl Fn(News)) {
    let mut last = None;
    loop {
        let alarms = match node {
            Ok(node) => node.get::<Answer>("/scada/alarms").map(AlarmList::from),
            Err(problem) => Err(problem.clone()),
        };
        if last.as_ref() != Some(&alarms) {
            tell(News::Alarms(alarms.clone()));
            last = Some(alarms);
        }
        match names.recv_timeout(PERIOD) {
            Ok((number, name)) => {
                let path = format!("/scada/alarms/{}/ack", encoded(&name));
                let result = match node {
                    Ok(node) => node.post(&path),
                    Err(problem) => Err(problem.clone()),
                };
                tell(News::Acknowledged(number, result));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The alarms as the node sends them.
#[derive(Debug, Deserialize)]
struct Answer {
    alarms: BTreeMap<String, Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    status: Status,
    value: Option<String>,
    /// Milliseconds since the start of 1970. 0 if it never changed.
    changed_ms: u64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Normal,
    Active,
    Acked,
    Cleared,
}

impl From<Answer> for AlarmList {
    fn from(answer: Answer) -> Self {
        let alarms = answer.alarms.into_iter().map(|(name, entry)| {
            let changed = Time::try_from(entry.changed_ms).ok();
            Alarm {
                name,
                state: match entry.status {
                    Status::Normal => AlarmState::Normal,
                    Status::Active => AlarmState::Active,
                    Status::Acked => AlarmState::Acknowledged,
                    Status::Cleared => AlarmState::Cleared,
                },
                value: entry.value.unwrap_or_default(),
                changed: changed
                    .filter(|changed| *changed > 0)
                    .and_then(|changed| changed.checked_mul(1000)),
            }
        });
        Self {
            alarms: alarms.collect(),
        }
    }
}

/// A name as a part of a path.
fn encoded(name: &str) -> String {
    let mut path = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            path.push(char::from(byte));
        } else {
            path.push_str(&format!("%{byte:02X}"));
        }
    }
    path
}

#[cfg(test)]
#[path = "alarms_tests.rs"]
mod alarms_tests;
