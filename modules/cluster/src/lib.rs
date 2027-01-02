//! The connections to the nodes of a cluster of bulkhead, as the service `bulkhead.cluster`. The crate `cluster-data`
//! describes it.
//!
//! The module has no panel, and starts with the shell. So the user hears that a node is gone wherever they look. On its
//! page in the options, they name the file with the nodes and the key.
//!
//! A thread has a connection to every node, also to the standby and the witness, and asks each of them how it is. A
//! switchover goes to the node that the caller names. No command is ever sent twice.
#![forbid(unsafe_code)]

mod changes;
mod contacts;
mod events;
mod facts;
mod settings;
#[cfg(test)]
mod test_node;
mod watch;

use std::collections::HashMap;

use bulkhead_admin_client::Event;
use cluster_data::{Cluster, MAX_EVENTS, Message, SERVICE, STATE, SWITCHOVER};
use panework::egui::{CentralPanel, ScrollArea, Ui};
use panework::{Host, Reply, ServiceError, StateError, UiModule, export_module};
use serde::{Deserialize, Serialize};

use crate::changes::Changes;
use crate::settings::{Page, Settings};
use crate::watch::{News, Watch};

const PAGE: &str = "cluster.settings";
/// Version of the saved state. A later one may look different.
const STATE_VERSION: u32 = 1;
/// Why there are no nodes if the user has not asked for any.
const DISABLED: &str = "The page \"Cluster\" in the options names no cluster";

#[derive(Default)]
struct Module {
    settings: Settings,
    page: Page,
    cluster: Cluster,
    /// `None` if there is nothing to watch.
    watch: Option<Watch>,
    has_started: bool,
    changes: Changes,
    /// What the status line says.
    said: String,
    /// Those who have given a command that is not answered yet, by number.
    waiting: HashMap<u64, Reply>,
    /// How many commands there were.
    count: u64,
}

/// What is saved.
#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    settings: Settings,
}

impl UiModule for Module {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if panel_id != PAGE {
            ui.label(format!("The cluster module has no panel {panel_id:?}."));
            return;
        }
        self.start(host);
        let chosen = CentralPanel::default().show(ui, |ui| {
            let area = ScrollArea::vertical().auto_shrink(false);
            area.show(ui, |ui| self.page.show(ui, &self.settings, &self.cluster))
                .inner
        });
        if let Some(settings) = chosen.inner {
            self.settings = settings;
            self.connect(host);
        }
    }

    fn request(&mut self, service: &str, method: &str, request: &[u8], reply: Reply, host: &Host) {
        self.start(host);
        match (service, method) {
            (SERVICE, name) if name == STATE.name() => {
                reply.send(self.cluster.encode().map_err(ServiceError::new));
            }
            (SERVICE, name) if name == SWITCHOVER.name() => self.switch_over(request, reply),
            _ => reply.send(Err(ServiceError::new(format!(
                "no method {service}/{method}"
            )))),
        }
    }

    /// The first call comes right after the module was loaded.
    fn woken(&mut self, host: &Host) {
        self.start(host);
        let mut has_changed = false;
        while let Some(watch) = &self.watch {
            match watch.next() {
                Ok(Some(news)) => has_changed |= self.hear(news),
                Ok(None) => break,
                Err(reason) => {
                    self.watch = None;
                    self.waiting.clear();
                    self.cluster = failed(reason);
                    has_changed = true;
                }
            }
        }
        if has_changed {
            self.tell(host);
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

impl Module {
    /// Connects, if this is the first call since the module was loaded.
    fn start(&mut self, host: &Host) {
        if !self.has_started {
            self.connect(host);
        }
    }

    /// Connects to the nodes that the settings name now, and forgets the ones from before.
    fn connect(&mut self, host: &Host) {
        self.has_started = true;
        self.watch = None;
        self.changes = Changes::default();
        for (_, reply) in self.waiting.drain() {
            let reason =
                "the settings were changed before the answer, so it can have happened or not";
            reply.send(Err(ServiceError::new(reason)));
        }
        self.cluster = if self.settings.enabled {
            match contacts::read(&self.settings.contacts) {
                Ok(contacts) => {
                    let nodes = contacts.nodes.iter().map(watch::unknown).collect();
                    let waker = host.waker();
                    self.watch = Some(Watch::new(contacts, move || waker.wake()));
                    Cluster {
                        nodes,
                        ..Cluster::default()
                    }
                }
                Err(reason) => failed(reason),
            }
        } else {
            failed(DISABLED.to_owned())
        };
        self.tell(host);
    }

    /// Returns whether the state is another one now.
    fn hear(&mut self, news: News) -> bool {
        match news {
            News::Node(index, node) => {
                if let Some(place) = self.cluster.nodes.get_mut(index) {
                    *place = *node;
                }
                true
            }
            News::Event(index, event) => self.note(index, &event),
            News::Done(number, answer) => {
                if let Some(reply) = self.waiting.remove(&number) {
                    reply.send(answer.map(String::into_bytes).map_err(ServiceError::new));
                }
                false
            }
        }
    }

    /// Returns whether the event says anything new.
    fn note(&mut self, index: usize, event: &Event) -> bool {
        let Some(node) = self.cluster.nodes.get(index) else {
            return false;
        };
        let is_state = matches!(event.kind.as_str(), "member" | "failover");
        let event = cluster_data::Event {
            time: i64::try_from(event.time_ms).unwrap_or(i64::MAX),
            node: node.name.clone(),
            text: events::describe(event, &self.cluster),
        };
        let events = &mut self.cluster.events;
        // A node says for each of its connections that another one is down, and repeats its role now and then.
        let mut before = events.iter().rev();
        let last = before.find(|before| before.node == event.node);
        if is_state && last.is_some_and(|last| last.text == event.text) {
            return false;
        }
        if events.len() >= MAX_EVENTS {
            events.remove(0);
        }
        events.push(event);
        true
    }

    /// Tells the user and the other modules that something is different.
    fn tell(&mut self, host: &Host) {
        for (level, text) in self.changes.of(&self.cluster) {
            // The panel of another module says it too.
            let _ = host.notify(level, &text);
        }
        let status = if self.settings.enabled {
            changes::status(&self.cluster)
        } else {
            String::new()
        };
        if status != self.said {
            // Without the status line, the settings page still says it.
            let _ = host.set_status(&status);
            self.said = status;
        }
        // Fails only if nobody uses the service.
        let _ = host.service_changed(SERVICE);
    }

    /// `name` is that of the node that the caller takes for the primary. The node itself decides whether it is.
    fn switch_over(&mut self, name: &[u8], reply: Reply) {
        let mut nodes = self.cluster.nodes.iter();
        let found = nodes.position(|node| node.name.as_bytes() == name);
        let is_connected = |index: usize| self.cluster.nodes[index].is_connected();
        let answer = match (found, &self.watch) {
            (None, _) | (_, None) => "there is no such node",
            (Some(index), _) if !is_connected(index) => "there is no connection to this node",
            (Some(index), Some(watch)) => {
                self.count += 1;
                self.waiting.insert(self.count, reply);
                watch.switch_over(self.count, index);
                return;
            }
        };
        reply.send(Err(ServiceError::new(answer)));
    }
}

/// There are no nodes, for this reason.
fn failed(reason: String) -> Cluster {
    Cluster {
        problem: Some(reason),
        ..Cluster::default()
    }
}

export_module!(Module);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
