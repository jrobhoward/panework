//! A panework module that fails on purpose, to try out how the shell copes. It panics by design, unlike
//! any other code in this project.
//!
//! Tests bundle it several times under different IDs. So it only looks at the last part of a command ID:
//!
//! - `panic` panics.
//! - `cycle` asks the service `peer.relay` to run the same command, which this module is still busy with.
//! - `take-keys` has the panels take the keys for Find, and try to take F6.
//! - `animate` makes the panels ask for a new frame all the time.
//! - `slow` makes each frame take 20 ms longer, until it is run again.
//! - `later` starts a thread that asks for a redraw after a moment.
//! - `picture` shows a picture for a single frame.
//! - `announce` reports that the service `peer.relay` changed.
//! - `select` selects a text, and `select-fatal` one that makes other instances panic. `deselect` selects
//!   nothing.
//! - `delete-note` selects note 1 of the module `notes`, and has it deleted at once.
//! - `show-menu` asks for the menu for what is selected, which is refused. `keep-menu` makes the panels ask for it in
//!   every frame, until it is run again. A right click or a long touch in a panel opens it, if this module has selected something.
//! - `run-needy` runs the command `peer.needy`. `needy` does nothing.
//! - `panic-on-drop` makes it panic when something is dropped on its panel.
//! - `drag-other` changes the kind of what can be dragged to one that no module accepts.
//! - `peer-refuse` and `peer-panic` ask the service to refuse the request, or to panic. `peer-who` and `request-who` ask
//!   it which module is calling.
//! - `request-later`, `request-never`, `request-forget`, `request-refuse` and `request-panic` ask the service for
//!   something that can be answered later. It answers when a thread is done, never, with an error since it drops the
//!   request, with an error, or panics.
//! - `ask` asks a question with two buttons. If the second one is clicked, it panics. `open-file` and `save-file` open
//!   the system's dialogs. `call-dialogs` asks for a question in a way that is refused.
//! - `work` starts a thread that works for 10 seconds, unless the user cancels that. `start-task`, `start-fixed-task`,
//!   `step-task` and `end-task` do the same by hand, for the task that was started last. The second one can't be
//!   cancelled.
//! - `status` and `clear-status` set the text of the status line. `notify` and `warn` show a notification.
//! - `offer` says that the panel `main` can do all standard commands, and `offer-copy` says that of the copy that was opened
//!   last. `offer-nothing` takes the first one back. `offer-other` tries it with the panel `peer.main`, and
//!   `offer-settings` with the settings page, and `offer-properties` with the page with properties.
//! - `open-copy` opens a copy of the panel whose ID is the first part of the command ID and `copies`. The
//!   commands that follow are for the copy that was opened last. After a restart, that is the first one.
//! - `show-copy` shows it. `show-other` tries to show the panel `peer.main`.
//! - `close-copy` closes it.
//! - `show-settings` opens the settings page `settings` of the module in the first part of the command ID. The page looks
//!   like the panel. `show-properties` opens the page `properties`, which looks the same.
//! - `modify` marks it as modified, with the title `Changed`. `reload` takes the mark away.
//! - `save-refuse`, `save-panic` and `save-later` say what happens when the panel is to be saved the next time.
//!   In the last case, the mark stays until `reload` is run.
//!
//! It opens files that end with `.txt`, which it does not read. Those whose name begins with `refused` or `panic` lead to
//! just that.
//!
//! When a service changes, it counts that. If the name of the service ends with `.fatal`, it panics.
//!
//! The panel has a link to a web page, and one to a file, which the shell refuses to open.
//!
//! A text can be dragged out of the panel, to any module that takes text, and dropped on it. Notes and files can be dropped on it too.
//!
//! The answer to the last call is shown in the panel, and is also the module's saved state. A saved state
//! that starts with `bad` is refused.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
use std::{mem, thread};

use panework::egui::{Button, CentralPanel, Color32, ColorImage, Sense, TextureOptions, Ui};
use panework::status_line::NoticeLevel;
use panework::{
    Answer, CallError, DropZone, Host, Message, Method, OpenError, Reply, Request, RequestId,
    SaveError, SelectionItem, ServiceError, StandardCommand, StateError, UiModule, export_module,
    kind,
};

/// Provided by another instance of this module in tests.
const PEER: &str = "peer.relay";
/// A method of the historian. In tests, this module can be a source that has no values. What exactly is asked for does
/// not matter.
const VALUES: Method<(), String> = Method::new("historian.source", "values");
/// Methods that other modules are asked for with a request.
const LATER: [&str; 6] = ["forget", "later", "never", "panic", "refuse", "who"];
/// The kind of item that this module selects and drags.
const TEXT: &str = "crashy.text";
const ALL: [StandardCommand; 4] = [
    StandardCommand::Undo,
    StandardCommand::Redo,
    StandardCommand::Find,
    StandardCommand::SaveAs,
];
/// The parts of the work that a thread does.
const STEPS: u16 = 100;
/// How long each part takes.
const STEP: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Crashy {
    answer: String,
    /// How often a service or the selection has changed.
    changes: u32,
    animate: bool,
    take_keys: bool,
    slow: bool,
    panic_on_drop: bool,
    drag_other: bool,
    keep_menu: bool,
    show_picture: bool,
    /// The copy of a panel that was opened last.
    copy: String,
    /// The last part of the command that says how the next attempt to save goes.
    save: String,
    /// Requests that a thread is working on.
    working: Vec<(Receiver<String>, Reply<String>)>,
    /// Requests that are never answered.
    ignored: Vec<Reply<String>>,
    /// Questions that the user has not answered yet.
    questions: Vec<RequestId<Option<usize>>>,
    /// Dialogs for files that are open.
    files: Vec<RequestId<Option<PathBuf>>>,
    /// Tasks in the status line.
    tasks: Vec<RequestId<bool>>,
    /// Requests to the other instance of this module.
    asked: Vec<RequestId<String>>,
    /// How many requests it has refused.
    refused: u32,
    /// The tasks among them that a thread works on.
    work: Vec<Work>,
}

/// Shared with the thread that works.
#[derive(Clone)]
struct Work {
    task: RequestId<bool>,
    steps: Arc<AtomicU16>,
    stop: Arc<AtomicBool>,
    is_over: Arc<AtomicBool>,
}

impl UiModule for Crashy {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if self.copy.is_empty() && panel_id.contains('#') {
            panel_id.clone_into(&mut self.copy);
        }
        CentralPanel::default().show(ui, |ui| {
            // Before the widgets, which are in front of it then.
            let place = ui.interact(
                ui.max_rect(),
                ui.make_persistent_id("place"),
                Sense::click(),
            );
            ui.label("This module fails on purpose. The shell and the other modules should go on.");
            if ui.button("Crash").clicked() {
                panic!("the Crash button was clicked");
            }
            if ui.button("Call itself").clicked() {
                self.answer = answer(host.run_command("crashy.panic").map(|()| String::new()));
            }
            if ui
                .add(Button::new("Drag me").sense(Sense::drag()))
                .drag_started()
            {
                let kinds = if self.drag_other {
                    vec!["crashy.other"]
                } else {
                    // The second one is for modules that know nothing of this one.
                    vec![TEXT, kind::TEXT]
                };
                let items: Vec<_> = kinds.iter().map(|kind| item(kind, "a text")).collect();
                self.answer = answer(host.start_drag("a label", &items).map(|()| String::new()));
            }
            match host.drop_zone(ui.max_rect(), &[TEXT, "notes.note", kind::TEXT, kind::FILE]) {
                DropZone::Hovered => drop(ui.label("It can be dropped here.")),
                DropZone::Dropped(items) => {
                    assert!(!self.panic_on_drop, "something was dropped");
                    // They are all the same thing in different forms.
                    let item = items
                        .first()
                        .map(|item| String::from_utf8_lossy(&item.data));
                    self.answer = format!("dropped {:?}", item.unwrap_or_default());
                }
                _ => {}
            }
            // Also after a long touch.
            if place.secondary_clicked() || self.keep_menu {
                self.answer = answer(host.show_context_menu().map(|()| String::new()));
            }
            if self.take_keys {
                host.take_keys(&["Mod+F", "F6"]);
            }
            if self.animate || self.keep_menu {
                ui.ctx().request_repaint();
            }
            if self.slow {
                thread::sleep(Duration::from_millis(20));
            }
            if mem::take(&mut self.show_picture) {
                let image = ColorImage::filled([8, 8], Color32::RED);
                // Dropped at the end of this frame.
                let picture = ui
                    .ctx()
                    .load_texture("picture", image, TextureOptions::LINEAR);
                ui.image(&picture);
            }
            if !self.answer.is_empty() {
                ui.label(format!("The shell answered: {}", self.answer));
            }
            ui.horizontal(|ui| {
                ui.hyperlink_to("Open a web page", "https://docs.rs/egui");
                // Otherwise a module could have any program of the system run.
                ui.hyperlink_to("Open a file, which is refused", "file:///etc/hosts");
            });
        });
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        let result = match command_id.rsplit('.').next() {
            Some("panic") => panic!("the command {command_id} was run"),
            Some("cycle") => host.call_service(peer("run_command"), &command_id.to_owned()),
            Some("panic-on-drop") => return self.panic_on_drop = true,
            Some("drag-other") => return self.drag_other = true,
            Some("animate") => return self.animate = true,
            Some("take-keys") => return self.take_keys = true,
            Some("slow") => return self.slow = !self.slow,
            Some("picture") => return self.show_picture = true,
            Some("later") => {
                let waker = host.waker();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(50));
                    waker.wake();
                });
                return;
            }
            Some("announce") => host.service_changed(PEER).map(|()| String::new()),
            Some("select") => select(host, TEXT, "a text"),
            Some("select-fatal") => select(host, "crashy.fatal", "a text"),
            Some("deselect") => host.set_selection(&[]).map(|()| String::new()),
            Some("delete-note") => select(host, "notes.note", "1")
                .and_then(|_| host.run_command("notes.delete").map(|()| String::new())),
            Some("show-menu") => host.show_context_menu().map(|()| String::new()),
            Some("keep-menu") => return self.keep_menu = !self.keep_menu,
            Some("run-needy") => host.run_command("peer.needy").map(|()| String::new()),
            Some("peer-refuse") => host.call_service(peer("refuse"), &String::new()),
            Some("peer-panic") => host.call_service(peer("panic"), &String::new()),
            Some("peer-who") => host.call_service(peer("who"), &String::new()),
            Some(how) if how.starts_with("request-") => {
                let wanted = how.trim_start_matches("request-");
                let name = LATER.into_iter().find(|name| *name == wanted);
                let method = peer(name.unwrap_or("unknown"));
                let asked = host.request_service(method, &"a request".to_owned());
                requested(asked, &mut self.asked)
            }
            Some("ask") => {
                let buttons = ["Go on", "Crash too"];
                let asked = host.ask("Crashy asks", "What should the module do?", &buttons);
                requested(asked, &mut self.questions)
            }
            Some("open-file") => {
                let opened = host.open_file("Choose a file", &[("Text", &["txt", "md"])]);
                requested(opened, &mut self.files)
            }
            Some("save-file") => {
                let opened = host.save_file("Save a file", "a/b.txt", &[]);
                requested(opened, &mut self.files)
            }
            Some("call-dialogs") => {
                let ask = Method::<(), String>::new("shell.dialogs", "ask");
                host.call_service(ask, &())
            }
            Some("work") => self.work(host),
            Some("start-task") => requested(host.start_task("A task", true), &mut self.tasks),
            Some("start-fixed-task") => {
                requested(host.start_task("A fixed task", false), &mut self.tasks)
            }
            Some("step-task") => self.last_task().and_then(|task| {
                host.update_task(task, "1 of 2", Some(0.5))
                    .map(|()| String::new())
            }),
            Some("end-task") => self
                .last_task()
                .and_then(|task| host.end_task(task).map(|()| String::new())),
            Some("status") => host.set_status("crashy is well").map(|()| String::new()),
            Some("clear-status") => host.set_status("").map(|()| String::new()),
            Some("notify") => {
                let text = "Nothing is wrong.\nThis goes away by itself.";
                host.notify(NoticeLevel::Info, text).map(|()| String::new())
            }
            Some("warn") => {
                let text = "This is a warning. It stays until it is closed.";
                host.notify(NoticeLevel::Warning, text)
                    .map(|()| String::new())
            }
            Some("offer") => offer(host, &own_id(command_id, "main"), &ALL),
            Some("offer-nothing") => offer(host, &own_id(command_id, "main"), &[]),
            Some("offer-settings") => offer(host, &own_id(command_id, "settings"), &ALL),
            Some("offer-properties") => offer(host, &own_id(command_id, "properties"), &ALL),
            Some("offer-copy") => offer(host, &self.copy, &ALL),
            Some("offer-other") => offer(host, "peer.main", &ALL),
            Some("open-copy") => self.open_copy(command_id, host),
            Some("show-copy") => host.show_panel(&self.copy).map(|()| String::new()),
            Some("close-copy") => host.close_panel(&self.copy).map(|()| String::new()),
            Some("show-other") => host.show_panel("peer.main").map(|()| String::new()),
            Some("show-settings") => {
                let page = own_id(command_id, "settings");
                host.show_panel(&page).map(|()| String::new())
            }
            Some("show-properties") => {
                let page = own_id(command_id, "properties");
                host.show_panel(&page).map(|()| String::new())
            }
            Some("modify") => self.mark(host, true),
            Some("reload") => self.mark(host, false),
            Some(how @ ("save-refuse" | "save-panic" | "save-later")) => {
                return how.clone_into(&mut self.save);
            }
            _ => return,
        };
        self.answer = answer(result);
    }

    fn open_file(&mut self, path: &Path, _host: &Host) -> Result<(), OpenError> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        assert!(!name.starts_with("panic"), "{name} was opened");
        if name.starts_with("refused") {
            self.answer = format!("did not open {name}");
            return Err(OpenError::new("refused on purpose"));
        }
        self.answer = format!("opened {name}");
        Ok(())
    }

    fn serve(&mut self, request: Request, host: &Host) {
        let caller = request.caller().to_owned();
        request
            .answer(peer("who"), |_| Ok(format!("called by {caller}")))
            .answer(peer("run_command"), |command_id| {
                let result = host.run_command(&command_id).map(|()| String::new());
                Ok(format!("the command was: {}", answer(result)))
            })
            .answer(peer("panic"), |_| panic!("the method panic was called"))
            .answer(peer("refuse"), |_| self.refuse())
            .answer(VALUES, |()| self.refuse())
            .later(peer("later"), |words, reply| {
                let (sender, receiver) = mpsc::channel();
                let waker = host.waker();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(50));
                    // Fails only if the module has failed meanwhile.
                    let _ = sender.send(format!("done: {words}"));
                    waker.wake();
                });
                self.working.push((receiver, reply));
            })
            .later(peer("never"), |_, reply| self.ignored.push(reply))
            .later(peer("forget"), |_, reply| drop(reply));
    }

    fn answered(&mut self, answer: Answer, _host: &Host) {
        let mut tasks = self.tasks.iter();
        let task = tasks.find_map(|task| Some((*task, answer.to(*task)?)));
        let said = if let Some(button) = take(&mut self.questions, &answer) {
            assert_ne!(button, Ok(Some(1)), "the second button was clicked");
            button.map(|button| format!("the button {button:?}"))
        } else if let Some(file) = take(&mut self.files, &answer) {
            file.map(|file| format!("the file {file:?}"))
        } else if let Some((task, was_cancelled)) = task {
            if let Some(work) = self.work.iter().find(|work| work.task == task) {
                work.stop.store(true, Ordering::Release);
            }
            was_cancelled.map(|was_cancelled| format!("the task was cancelled: {was_cancelled}"))
        } else if let Some(text) = take(&mut self.asked, &answer) {
            text
        } else {
            return;
        };
        self.answer = said.unwrap_or_else(|error| format!("no answer: {error}"));
    }

    fn woken(&mut self, host: &Host) {
        if self.answer.is_empty() && self.work.is_empty() && self.working.is_empty() {
            self.answer = "woken without a reason".to_owned();
        }
        self.work.retain(|work| {
            let steps = work.steps.load(Ordering::Acquire);
            let text = format!("{steps} of {STEPS}");
            let progress = f32::from(steps) / f32::from(STEPS);
            // Fails only if the shell does not know the task, and then there is nothing to show.
            let _ = host.update_task(work.task, &text, Some(progress));
            let is_over = work.is_over.load(Ordering::Acquire);
            if is_over {
                let _ = host.end_task(work.task);
            }
            !is_over
        });
        for (receiver, reply) in mem::take(&mut self.working) {
            match receiver.try_recv() {
                Ok(answer) => reply.send(Ok(answer)),
                Err(_) => self.working.push((receiver, reply)),
            }
        }
    }

    fn service_changed(&mut self, service: &str, _host: &Host) {
        assert!(!service.ends_with(".fatal"), "{service} changed");
        self.changes += 1;
        self.answer = format!("{service} changed, number {}", self.changes);
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        let kinds: Vec<&str> = items.iter().map(|item| item.kind.as_str()).collect();
        assert!(
            !kinds.contains(&"crashy.fatal"),
            "crashy.fatal was selected"
        );
        self.changes += 1;
        self.answer = format!("selected {kinds:?}, number {}", self.changes);
    }

    fn drag_ended(&mut self, accepted: bool, _host: &Host) {
        self.answer = format!("the drag ended, accepted: {accepted}");
    }

    fn save_panel(&mut self, panel_id: &str, host: &Host) -> Result<(), SaveError> {
        match mem::take(&mut self.save).as_str() {
            "save-refuse" => return Err(SaveError::new("refused on purpose")),
            "save-panic" => panic!("{panel_id} was to be saved"),
            "save-later" => return Ok(()),
            _ => {}
        }
        self.answer = format!("saved {panel_id}");
        let marked = host.set_panel(panel_id, "Saved", false);
        marked.map_err(SaveError::new)
    }

    fn standard_command(&mut self, panel_id: &str, command: StandardCommand, _host: &Host) {
        self.answer = format!("{command:?} in {panel_id}");
    }

    fn panel_closed(&mut self, panel_id: &str, _host: &Host) {
        self.answer = format!("closed {panel_id}");
    }

    fn closing(&mut self, _host: &Host) {
        self.answer = "the shell closes".to_owned();
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.answer.clone().into_bytes()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        if state.starts_with(b"bad") {
            return Err(StateError::new("refused on purpose"));
        }
        self.answer = String::from_utf8(state.to_vec()).map_err(StateError::new)?;
        Ok(())
    }
}

impl Crashy {
    /// Works on a thread of its own, step by step, and looks after each step whether it should stop.
    fn work(&mut self, host: &Host) -> Result<String, CallError> {
        let work = Work {
            task: host.start_task("Working", true)?,
            steps: Arc::default(),
            stop: Arc::default(),
            is_over: Arc::default(),
        };
        self.tasks.push(work.task);
        self.work.push(work.clone());
        let waker = host.waker();
        thread::spawn(move || {
            for step in 1..=STEPS {
                thread::sleep(STEP);
                if work.stop.load(Ordering::Acquire) {
                    break;
                }
                work.steps.store(step, Ordering::Release);
                waker.wake();
            }
            work.is_over.store(true, Ordering::Release);
            waker.wake();
        });
        Ok("working".to_owned())
    }

    fn refuse(&mut self) -> Result<String, ServiceError> {
        self.refused += 1;
        self.answer = format!("refused {} requests", self.refused);
        Err(ServiceError::new("refused on purpose"))
    }

    fn last_task(&self) -> Result<RequestId<bool>, CallError> {
        self.tasks.last().copied().ok_or(CallError::NotFound)
    }

    fn open_copy(&mut self, command_id: &str, host: &Host) -> Result<String, CallError> {
        self.copy = host.open_panel(&own_id(command_id, "copies"))?;
        Ok(self.copy.clone())
    }

    fn mark(&self, host: &Host, modified: bool) -> Result<String, CallError> {
        let title = if modified { "Changed" } else { "" };
        host.set_panel(&self.copy, title, modified)
            .map(|()| String::new())
    }
}

/// The ID of a panel or page of the module that has this command. Tests use the module under other names.
fn own_id(command_id: &str, name: &str) -> String {
    let module = command_id.split('.').next().unwrap_or_default();
    format!("{module}.{name}")
}

fn offer(host: &Host, panel_id: &str, commands: &[StandardCommand]) -> Result<String, CallError> {
    host.set_available_commands(panel_id, commands)
        .map(|()| String::new())
}

fn requested<A>(
    id: Result<RequestId<A>, CallError>,
    waiting: &mut Vec<RequestId<A>>,
) -> Result<String, CallError> {
    waiting.push(id?);
    Ok("requested".to_owned())
}

/// The answer to one of these, which does not wait any more then.
fn take<A: Message>(
    waiting: &mut Vec<RequestId<A>>,
    answer: &Answer,
) -> Option<Result<A, ServiceError>> {
    let mut all = waiting.iter().enumerate();
    let (place, answer) = all.find_map(|(place, id)| Some((place, answer.to(*id)?)))?;
    waiting.remove(place);
    Some(answer)
}

fn select(host: &Host, kind: &str, data: &str) -> Result<String, CallError> {
    host.set_selection(&[item(kind, data)])
        .map(|()| String::new())
}

fn item(kind: &str, data: &str) -> SelectionItem {
    SelectionItem {
        kind: kind.to_owned(),
        data: data.as_bytes().to_vec(),
    }
}

fn answer(result: Result<String, CallError>) -> String {
    match result {
        Ok(answer) if answer.is_empty() => "done".to_owned(),
        Ok(answer) => answer,
        Err(error) => error.to_string(),
    }
}

/// A method of the other instance of this module. All of them take and return texts.
const fn peer(name: &'static str) -> Method<String, String> {
    Method::new(PEER, name)
}

export_module!(Crashy);

#[cfg(test)]
#[path = "harness_tests.rs"]
mod harness_tests;
#[cfg(test)]
mod steps;
