//! The values of the data historian, as the service `historian.source`. The crate `historian-data` describes it.
//!
//! A service has one provider, so every kind of source belongs in this module: a plant that does not exist, with
//! calculated values since 2020, and a Postgres database with the tables of the crate `historian-postgres`. The user
//! chooses on the module's page in the shell's window with options.
//!
//! In addition, another thread can follow the current values of a node of bulkhead. They stay in memory. Each answer has
//! the stored values first, and then those that came in after them.
//!
//! The alarms of that node are the service `historian.alarms`. If they can't be had any more, a notification says so.
//!
//! A thread finds the values, since that can take a while. Requests wait in line there.
//!
//! The page for what is selected shows the unit and the description of a tag. They can be changed if the tag comes from
//! a database, and if the user has allowed that on the page with options.
#![forbid(unsafe_code)]

mod alarms;
mod bulkhead;
mod keychain;
mod live;
mod postgres;
mod reduce;
mod settings;
mod simulation;
mod tag_page;
mod worker;

use std::collections::HashMap;
use std::sync::Arc;

use historian_data::{
    ACKNOWLEDGE, ALARM_SERVICE, ALARMS, AlarmList, SERVICE, TAGS, TagList, VALUES, Values,
};
use panework::egui::{CentralPanel, ScrollArea, Ui};
use panework::status_line::NoticeLevel;
use panework::{
    Host, Reply, Request, SelectionItem, ServiceError, StateError, UiModule, export_module,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::alarms::Watch;
use crate::bulkhead::Follower;
use crate::keychain::{Keychain, SystemKeychain};
use crate::live::Live;
use crate::settings::{Choice, Origin, Page, Settings};
use crate::tag_page::{Access, Outcome, TagPage, Wish};
use crate::worker::{Connection, News, Subject, Worker};

const PAGE: &str = "source.settings";
const TAG_PAGE: &str = "source.tag";
/// Version of the saved state. A later one may look different.
const STATE_VERSION: u32 = 1;

struct Source {
    settings: Settings,
    keychain: Arc<dyn Keychain>,
    page: Page,
    /// The properties of the selected tag.
    tag_page: TagPage,
    worker: Option<Worker>,
    /// How the connection is. `None` if there is none to be had.
    connection: Option<Connection>,
    /// The values from the node of bulkhead since the start. Shared with the threads.
    live: Arc<Mutex<Live>>,
    follower: Option<Follower>,
    /// How the connection to the node is. `None` if there should be none.
    node: Option<Connection>,
    /// What the status line says.
    said: String,
    /// Watches the alarms of the node, once somebody has asked for them.
    watch: Option<Watch>,
    /// `None` as long as they are not known.
    alarms: Option<Result<AlarmList, String>>,
    /// Whether the user was told that they can't be had.
    has_no_alarms: bool,
    /// Those who have asked for the alarms before they were known.
    alarm_waiting: Vec<Reply<AlarmList>>,
    /// Those who want an alarm to be acknowledged, by number.
    acknowledging: HashMap<u64, Reply<()>>,
    /// Requests that the worker has not answered yet, by number.
    tags_waiting: HashMap<u64, Reply<TagList>>,
    values_waiting: HashMap<u64, Reply<Values>>,
    /// How many requests there were.
    count: u64,
}

impl Default for Source {
    fn default() -> Self {
        Self::new(Arc::new(SystemKeychain))
    }
}

/// What is saved.
#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    settings: Settings,
}

impl UiModule for Source {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        let area = ScrollArea::vertical().auto_shrink(false);
        match panel_id {
            PAGE => {
                let choice = CentralPanel::default().show(ui, |ui| {
                    let connections = (self.connection.as_ref(), self.node.as_ref());
                    area.show(ui, |ui| self.page.show(ui, &self.settings, connections))
                        .inner
                });
                if let Some(choice) = choice.inner {
                    self.change(choice, host);
                }
            }
            TAG_PAGE => {
                if self.tag_page.needs_tags() {
                    let number = self.ask(Subject::Tags, host);
                    self.tag_page.asked(number);
                }
                let access = match self.settings.origin {
                    Origin::Calculated => Access::Calculated,
                    Origin::Postgres if self.settings.describe => Access::Allowed,
                    Origin::Postgres => Access::Forbidden,
                };
                let wish = CentralPanel::default().show(ui, |ui| {
                    area.show(ui, |ui| self.tag_page.show(ui, access)).inner
                });
                if let Some(wish) = wish.inner {
                    self.fulfil(wish, host);
                    // The page has been drawn already.
                    ui.ctx().request_repaint();
                }
            }
            _ => drop(ui.label(format!("The source module has no panel {panel_id:?}."))),
        }
    }

    fn selection_changed(&mut self, items: &[SelectionItem], host: &Host) {
        for wish in self.tag_page.select(items) {
            self.fulfil(wish, host);
        }
    }

    fn serve(&mut self, request: Request, host: &Host) {
        request
            .later(TAGS, |(), reply| {
                let number = self.ask(Subject::Tags, host);
                self.tags_waiting.insert(number, reply);
            })
            .later(VALUES, |request, reply| {
                let number = self.ask(Subject::Values(request), host);
                self.values_waiting.insert(number, reply);
            })
            .later(ALARMS, |(), reply| self.send_alarms(reply, host))
            .later(ACKNOWLEDGE, |name, reply| {
                self.acknowledge(name, reply, host);
            });
    }

    fn woken(&mut self, host: &Host) {
        while let Some(news) = self.follower.as_ref().and_then(Follower::next) {
            match news {
                bulkhead::News::Connection(connection) => {
                    self.node = Some(connection);
                    self.say(host);
                }
                bulkhead::News::Tags => self.tell_of_change(host),
            }
        }
        while let Some(news) = self.watch.as_ref().and_then(Watch::next) {
            self.hear_of_alarms(news, host);
        }
        while let Some(worker) = &self.worker {
            match worker.next() {
                Ok(Some(News::Tags(number, tags))) => match self.tags_waiting.remove(&number) {
                    Some(reply) => reply.send_encoded(tags.map_err(ServiceError::new)),
                    None => self.tag_page.hear_tags(number, tags),
                },
                Ok(Some(News::Values(number, values))) => {
                    if let Some(reply) = self.values_waiting.remove(&number) {
                        reply.send_encoded(values.map_err(ServiceError::new));
                    }
                }
                Ok(Some(News::Described(number, answer))) => {
                    if let Some(outcome) = self.tag_page.hear(number, &answer) {
                        self.follow_up(outcome, host);
                    }
                }
                Ok(Some(News::Connection(connection))) => self.follow(connection, host),
                Ok(None) => return,
                Err(_) => {
                    // The thread has panicked. Those who wait get an error, and the next request starts another one.
                    self.worker = None;
                    self.forget_waiting();
                    for outcome in self.tag_page.interrupt("the module had a problem") {
                        self.follow_up(outcome, host);
                    }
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
            tag_page: TagPage::default(),
            worker: None,
            connection: None,
            live: Arc::default(),
            follower: None,
            node: None,
            said: String::new(),
            watch: None,
            alarms: None,
            has_no_alarms: false,
            alarm_waiting: Vec::new(),
            acknowledging: HashMap::new(),
            tags_waiting: HashMap::new(),
            values_waiting: HashMap::new(),
            count: 0,
        }
    }

    /// Gives up what the worker has not answered. Those who wait get an error.
    fn forget_waiting(&mut self) {
        self.tags_waiting.clear();
        self.values_waiting.clear();
    }

    /// Returns the number that the answer will have.
    fn ask(&mut self, subject: Subject, host: &Host) -> u64 {
        self.count += 1;
        let number = self.count;
        self.follow_node(host);
        self.worker(None, host).ask(number, subject);
        number
    }

    /// Does what the user wants on the page for tags.
    fn fulfil(&mut self, wish: Wish, host: &Host) {
        match wish {
            Wish::Save(name, change) => {
                let subject = Subject::Describe(name.clone(), change.clone());
                let number = self.ask(subject, host);
                self.tag_page.saving(number, name, change);
            }
            Wish::ShowOptions => {
                // The manifest has this page.
                let _ = host.show_panel(PAGE);
            }
            Wish::Tell(problem) => {
                // The page still says it once the tag is selected again.
                let _ = host.notify(NoticeLevel::Warning, &problem);
            }
        }
    }

    fn follow_up(&mut self, outcome: Outcome, host: &Host) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Changed => self.tell_of_change(host),
            Outcome::Refused(problem) => self.fulfil(Wish::Tell(problem), host),
        }
    }

    /// Says that there are other tags or values than before, to everybody and to the own page.
    fn tell_of_change(&mut self, host: &Host) {
        self.tag_page.expect_others();
        // Fails only if nobody uses the service.
        let _ = host.service_changed(SERVICE);
    }

    fn worker(&mut self, password: Option<String>, host: &Host) -> &Worker {
        self.worker.get_or_insert_with(|| {
            let waker = host.waker();
            let wake = move || waker.wake();
            let (keychain, live) = (Arc::clone(&self.keychain), Arc::clone(&self.live));
            Worker::new(&self.settings, password, keychain, live, wake)
        })
    }

    /// Starts to follow the node, if that should be done and is not yet.
    fn follow_node(&mut self, host: &Host) {
        let settings = &self.settings.bulkhead;
        if settings.enabled && self.follower.is_none() {
            let waker = host.waker();
            let wake = move || waker.wake();
            self.follower = Some(Follower::new(settings, Arc::clone(&self.live), wake));
            self.node = Some(Connection::Connecting);
        }
    }

    /// The watch of the alarms, which starts now if there was none. Fails if there is no node.
    fn watch(&mut self, host: &Host) -> Result<&Watch, ServiceError> {
        let settings = &self.settings.bulkhead;
        if !settings.enabled {
            let problem = "the page \"Historian\" in the options names no node of bulkhead";
            return Err(ServiceError::new(problem));
        }
        Ok(self.watch.get_or_insert_with(|| {
            let waker = host.waker();
            Watch::new(settings, move || waker.wake())
        }))
    }

    fn send_alarms(&mut self, reply: Reply<AlarmList>, host: &Host) {
        if let Err(error) = self.watch(host) {
            reply.send(Err(error));
            return;
        }
        match &self.alarms {
            Some(alarms) => reply.send(alarms.clone().map_err(ServiceError::new)),
            None => self.alarm_waiting.push(reply),
        }
    }

    fn acknowledge(&mut self, name: String, reply: Reply<()>, host: &Host) {
        let number = self.count + 1;
        match self.watch(host) {
            Ok(watch) => {
                watch.acknowledge(number, name);
                self.count = number;
                self.acknowledging.insert(number, reply);
            }
            Err(error) => reply.send(Err(error)),
        }
    }

    fn hear_of_alarms(&mut self, news: alarms::News, host: &Host) {
        match news {
            alarms::News::Alarms(alarms) => {
                self.tell_of_connection(alarms.as_ref().err(), host);
                for reply in self.alarm_waiting.drain(..) {
                    reply.send(alarms.clone().map_err(ServiceError::new));
                }
                if self.alarms.replace(alarms).is_some() {
                    // Fails only if nobody uses the service.
                    let _ = host.service_changed(ALARM_SERVICE);
                }
            }
            alarms::News::Acknowledged(number, result) => {
                if let Some(reply) = self.acknowledging.remove(&number) {
                    reply.send(result.map_err(ServiceError::new));
                }
            }
        }
    }

    /// Tells the user if no alarm can be heard of any more, and when that is over. Nobody else would notice.
    fn tell_of_connection(&mut self, problem: Option<&String>, host: &Host) {
        let (level, text) = match problem {
            Some(problem) if !self.has_no_alarms => {
                let text = format!("Alarms of bulkhead can't be seen at the moment: {problem}");
                (NoticeLevel::Warning, text)
            }
            None if self.has_no_alarms => {
                let text = "Alarms of bulkhead can be seen again.".to_owned();
                (NoticeLevel::Info, text)
            }
            _ => return,
        };
        self.has_no_alarms = problem.is_some();
        // Whoever shows the alarms says it too.
        let _ = host.notify(level, &text);
    }

    /// Takes the values from somewhere else. Those who wait get an error, and ask again since the service has changed.
    fn change(&mut self, choice: Choice, host: &Host) {
        match choice {
            Choice::Describe(describe) => {
                self.settings.describe = describe;
                self.tag_page.give_up();
                return;
            }
            Choice::Stored {
                origin,
                postgres,
                password,
            } => {
                self.settings.origin = origin;
                self.settings.postgres = postgres;
                self.worker = None;
                self.forget_waiting();
                self.tag_page.reset();
                self.connection = None;
                self.worker(password, host);
            }
            Choice::Current(bulkhead) => {
                self.settings.bulkhead = bulkhead;
                // In this order, so that the old thread can't add anything afterwards.
                self.follower = None;
                *self.live.lock() = Live::default();
                self.node = None;
                self.watch = None;
                self.alarms = None;
                self.has_no_alarms = false;
                self.alarm_waiting.clear();
                self.acknowledging.clear();
                let _ = host.service_changed(ALARM_SERVICE);
            }
        }
        self.follow_node(host);
        self.say(host);
        self.tell_of_change(host);
    }

    fn follow(&mut self, connection: Connection, host: &Host) {
        let before = self.connection.replace(connection);
        self.say(host);
        match &self.connection {
            Some(Connection::Connected { .. }) => {
                if matches!(before, Some(Connection::Missing { .. })) {
                    // Whoever has asked meanwhile got an error.
                    self.tell_of_change(host);
                }
            }
            Some(Connection::Missing {
                tries_again: false, ..
            }) => {
                // Only other settings can help. Without the page, the user still sees the status line.
                let _ = host.show_panel(PAGE);
            }
            _ => {}
        }
    }

    /// Has the status line say which connections are missing.
    fn say(&mut self, host: &Host) {
        let connections = [("Historian", &self.connection), ("bulkhead", &self.node)];
        let missing = connections
            .into_iter()
            .filter_map(|(name, connection)| match connection {
                Some(connection @ Connection::Missing { .. }) => {
                    Some(format!("{name}: {connection}"))
                }
                _ => None,
            });
        let text = missing.collect::<Vec<_>>().join(" ");
        if text != self.said {
            // Without the status line, the settings page still says it.
            let _ = host.set_status(&text);
            self.said = text;
        }
    }
}

export_module!(Source);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
