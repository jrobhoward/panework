//! Tests of a module without the shell, with the feature `testing`.
//!
//! A [`Harness`] runs a module in the process of the test. It needs no library and opens no window. Turn the feature on
//! for tests only:
//!
//! ```toml
//! [dev-dependencies]
//! panework = { version = "0.1", features = ["testing"] }
//! ```
//!
//! ```ignore
//! let mut test = Harness::<Search>::new(include_str!("../module.json"));
//! test.serve("notes.store", |request| {
//!     request.answer(LIST, |()| Ok(notes()));
//! });
//!
//! let mut panel = test.panel("search.results");
//! panel.click("Search the notes");
//! panel.type_text("milk");
//!
//! assert!(panel.shows("1 of 3 notes"));
//! ```
//!
//! It works like the shell where a module can notice it. Input takes the same way to the module, a panel is drawn for
//! the same reasons only, and calls are refused for the same reasons. So a test can find a panel that is not drawn
//! again after a change, or a service that is missing in the manifest.
//!
//! The test plays the user, the shell and all other modules: it answers dialogs and requests, selects things and drops
//! them on panels. What the module has done with the shell can be looked at, such as its notifications.
//!
//! What it can't tell: how a panel looks, whether the library loads, and how several modules work together. There is no
//! GPU either, so `Host::canvas` is refused.
//!
//! If a step is not possible, such as a click on something that is not there, the test panics and says what there is.
#![allow(
    clippy::expect_used,
    reason = "only tests use this, and a failure should fail them"
)]

mod panel;
mod screen;
mod shell;

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use pw_abi::message::{self, AnswerResult, Request, Selection, ServiceCall};
use pw_abi::{ABI_VERSION, encode};
use pw_manifest::{ModuleManifest, resolve};
pub use pw_rules::{Dialog, DialogChoice, DialogContent, Notice, Task};
use pw_rules::{Provider, properties_pages, shell_services};

use self::panel::View;
pub use self::panel::{Dragged, TestPanel};
pub use self::screen::Widget;
use self::shell::{MODULE, OTHERS, Shell};
use crate::{
    Answer, Host, Message, Method, OpenError, RequestId, SelectionItem, ServiceError, StateError,
    UiModule,
};

/// The time between two frames, in seconds.
const FRAME: f64 = 1.0 / 60.0;
/// How many frames the harness waits for a panel to come to rest. Some never do, such as one with an animation.
const MAX_FRAMES: usize = 60;
/// How long [`Harness::wait_until`] waits.
const PATIENCE: Duration = Duration::from_secs(30);

/// Runs a module without the shell. See the [module](self) for an example.
pub struct Harness<M> {
    module: M,
    host: Host,
    shell: &'static Shell,
    /// The panels that were used so far.
    views: BTreeMap<String, View>,
    /// The panel with the keyboard focus.
    focus: Option<String>,
    /// The keys such as Ctrl that are held, as in `FrameIn`.
    modifiers: u8,
    /// The time that the panels see, in seconds.
    time: f64,
    /// ID of the module that the test stands for.
    caller: String,
}

/// A request of the module to a service that nobody has answered yet. See [`Harness::requests`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingRequest {
    /// Name of the service.
    pub service: String,
    /// Name of the method.
    pub method: String,
    number: u64,
    request: Vec<u8>,
}

impl PendingRequest {
    /// What the module asks for.
    ///
    /// # Panics
    ///
    /// Panics if the request is for another method, or if the service could not read it.
    #[must_use]
    pub fn read<Q: Message, A>(&self, method: Method<Q, A>) -> Q {
        assert_eq!(
            (self.service.as_str(), self.method.as_str()),
            (method.service(), method.name()),
            "the request is for another method"
        );
        Q::decode(&self.request).expect("the service could not read the request")
    }
}

impl<M> fmt::Debug for Harness<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Harness")
            .field("module", &self.shell.manifest.id)
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}

/// The module, and what the user does with it as a whole.
impl<M: UiModule> Harness<M> {
    /// Starts the module. `manifest` is the text of its `module.json`.
    ///
    /// # Panics
    ///
    /// Panics if the shell would not accept the manifest.
    #[must_use]
    pub fn new(manifest: &str) -> Self
    where
        M: Default,
    {
        Self::with_module(M::default(), manifest)
    }

    /// Like [`Harness::new`], with a module that the test has made. It can have stand-ins for things outside of the
    /// shell, such as a database.
    ///
    /// # Panics
    ///
    /// Panics if the shell would not accept the manifest.
    #[must_use]
    pub fn with_module(module: M, manifest: &str) -> Self {
        let manifest = ModuleManifest::parse(manifest.as_bytes());
        let manifest = manifest.expect("the shell would refuse this manifest");
        assert_eq!(
            manifest.abi, ABI_VERSION,
            "the manifest is for another version of the shell's contract"
        );
        check_shell_services(&manifest);
        let shell = Shell::new(manifest);
        Self {
            module,
            host: Host::new(shell.table()),
            shell,
            views: BTreeMap::new(),
            focus: None,
            modifiers: 0,
            time: 0.0,
            caller: "test".to_owned(),
        }
    }

    /// Gives the module a state that it has saved before. The shell does this first, if there is one.
    ///
    /// # Errors
    ///
    /// Returns what the module has against it. The shell would tell the user, and go on with the module.
    pub fn restore(&mut self, state: &[u8]) -> Result<(), StateError> {
        let restored = self.module.restore_state(state);
        self.shell.request_redraw();
        restored
    }

    /// What the module would have saved now.
    pub fn save(&mut self) -> Vec<u8> {
        self.module.save_state()
    }

    /// Tells the module that the shell closes. The shell has saved the state before that. See [`Harness::save`].
    pub fn closing(&mut self) {
        self.module.closing(&self.host);
        self.after_call();
    }

    /// Runs a command of the module, as if it was chosen in a menu. If the manifest names a panel for it, that one is
    /// shown and gets the keyboard focus.
    ///
    /// # Panics
    ///
    /// Panics if the manifest has no such command, or if nothing is selected that the command needs. Its menu item is
    /// disabled then.
    pub fn command(&mut self, command_id: &str) {
        let command = self.shell.command(command_id);
        let command =
            command.unwrap_or_else(|| panic!("no command {command_id:?} in the manifest"));
        assert!(
            self.shell.has_needs(command),
            "the command {command_id} needs a selected item of the kind {:?}",
            command.needs
        );
        self.shell.context_menus.close();
        self.module.command(command_id, &self.host);
        self.after_call();
        if let Some(panel_id) = &command.panel {
            self.show(panel_id);
        }
    }

    /// Opens a file, as if the user had chosen it in `File/Open…`.
    ///
    /// # Errors
    ///
    /// Returns the reason of the module, which the shell would show.
    ///
    /// # Panics
    ///
    /// Panics if the path is not absolute, or if the manifest does not list such files.
    pub fn open_file(&mut self, path: impl AsRef<Path>) -> Result<(), OpenError> {
        let path = path.as_ref();
        assert!(
            path.is_absolute(),
            "the shell passes on only absolute paths"
        );
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        assert!(
            self.shell.manifest.opens(&name).is_some(),
            "the manifest does not list files like {name:?}"
        );
        let opened = self.module.open_file(path, &self.host);
        self.after_call();
        opened
    }

    /// Lets time pass for the panels, for example until a tooltip is shown. This does not take that long.
    pub fn pass(&mut self, time: Duration) {
        let end = self.time + time.as_secs_f64();
        while self.time < end {
            self.frame();
        }
    }

    /// Goes on until `is_done` returns true, for modules with threads. The module is told if one of them has called
    /// [`Waker::wake`](crate::Waker::wake).
    ///
    /// # Panics
    ///
    /// Panics if that takes longer than 30 seconds.
    pub fn wait_until(&mut self, mut is_done: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        self.settle();
        while !is_done(self) {
            assert!(
                start.elapsed() < PATIENCE,
                "nothing has happened for {PATIENCE:?}"
            );
            thread::sleep(Duration::from_millis(2));
            self.settle();
        }
    }
}

/// Other modules, which the test plays.
impl<M: UiModule> Harness<M> {
    /// Stands in for a service of another module. `service` gets the requests, as [`UiModule::serve`]
    /// would.
    ///
    /// Without this, a call fails as if the other module had failed, and a request goes on waiting. See
    /// [`Harness::requests`].
    ///
    /// # Panics
    ///
    /// Panics if the service is not in the manifest's `requires`, since the shell would refuse all calls. Also if it is
    /// one of the shell's.
    pub fn serve(&mut self, name: &str, service: impl FnMut(crate::Request) + 'static) {
        assert!(
            self.shell.requires(name),
            "the manifest does not require the service {name}"
        );
        let is_shell = shell_services().iter().any(|own| own.service == name);
        assert!(!is_shell, "the shell itself provides {name}");
        self.shell.serve(name, Box::new(service));
        self.settle();
    }

    /// The requests of the module that wait for an answer, the oldest first.
    #[must_use]
    pub fn requests(&self) -> Vec<PendingRequest> {
        let unanswered = self.shell.unanswered.borrow();
        let requests = unanswered
            .iter()
            .map(|Request { id, call }| PendingRequest {
                service: call.service.clone(),
                method: call.method.clone(),
                number: *id,
                request: call.payload.clone(),
            });
        requests.collect()
    }

    /// Answers one of the [`Harness::requests`]. A text instead of what the module expects is an answer that it can't
    /// read.
    ///
    /// # Panics
    ///
    /// Panics if it has an answer already.
    pub fn answer<A: Message>(&mut self, request: &PendingRequest, answer: &A) {
        let answer = answer.encode().expect("this can't be an answer");
        self.finish(request, Ok(answer));
    }

    /// Refuses one of the [`Harness::requests`], for this reason.
    ///
    /// # Panics
    ///
    /// Panics if it has an answer already.
    pub fn refuse(&mut self, request: &PendingRequest, reason: &str) {
        self.finish(request, Err(ServiceError::new(reason)));
    }

    fn finish(&mut self, request: &PendingRequest, answer: Result<Vec<u8>, ServiceError>) {
        let mut unanswered = self.shell.unanswered.borrow_mut();
        let mut waiting = unanswered.iter();
        let index = waiting.position(|waiting| waiting.id == request.number);
        let index = index.expect("this request does not wait for an answer");
        unanswered.remove(index);
        drop(unanswered);
        self.shell.finish(request.number, answer);
        self.settle();
    }

    /// Tells the module that a service would answer differently now.
    ///
    /// # Panics
    ///
    /// Panics if the service is not in the manifest's `requires`, since the shell would not tell the module.
    pub fn service_changed(&mut self, service: &str) {
        assert!(
            self.shell.requires(service),
            "the manifest does not require the service {service}"
        );
        self.module.service_changed(service, &self.host);
        self.after_call();
    }

    /// Lets the module run a command of another module. Without this, there is no such command.
    pub fn allow_command(&mut self, command_id: &str) {
        let mut known = self.shell.known_commands.borrow_mut();
        known.insert(command_id.to_owned());
    }

    /// The commands of other modules that the module has run since the last call.
    pub fn take_commands(&mut self) -> Vec<String> {
        self.shell.commands_run.take()
    }

    /// What is selected, in this module or in another one.
    #[must_use]
    pub fn selection(&self) -> Vec<SelectionItem> {
        self.shell.selected.get().0.items
    }

    /// Selects something in another module.
    pub fn select(&mut self, items: &[SelectionItem]) {
        let selection = Selection {
            items: items.to_vec(),
        };
        let selection = encode(&selection).expect("this can't be a selection");
        let selected = self.shell.select(OTHERS, &selection);
        selected.expect("the shell would refuse this selection");
        self.settle();
    }

    /// Makes the calls and requests that follow come from the module with this ID. Before, they come from `test`. See
    /// [`Request::caller`](crate::Request::caller).
    pub fn set_caller(&mut self, module_id: &str) {
        module_id.clone_into(&mut self.caller);
    }

    /// Calls a service of the module, and returns what it answers at once.
    ///
    /// # Errors
    ///
    /// Returns the error of the module, or that its answer can't be read.
    ///
    /// # Panics
    ///
    /// Panics if the service is not in the manifest's `provides`.
    pub fn call<Q: Message, A: Message>(
        &mut self,
        method: Method<Q, A>,
        request: &Q,
    ) -> Result<A, ServiceError> {
        self.check_provides(method.service());
        let (request, slot) = crate::Request::waiting(call(&self.caller, method, request));
        self.module.serve(request, &self.host);
        let answer = slot.take();
        self.after_call();
        A::decode(&answer?).map_err(ServiceError::new)
    }

    /// Makes a request to a service of the module, which can answer later. The answer is in
    /// [`Harness::take_answer`].
    ///
    /// # Panics
    ///
    /// Panics if the service is not in the manifest's `provides`.
    pub fn request<Q: Message, A>(&mut self, method: Method<Q, A>, request: &Q) -> RequestId<A> {
        self.check_provides(method.service());
        let call = call(&self.caller, method, request);
        let requests = &self.shell.requests;
        let id = requests.add(OTHERS, Provider::Module(MODULE));
        let id = id.expect("there are too many requests without an answer");
        let request = crate::Request::patient(call, self.host.ticket(id));
        self.module.serve(request, &self.host);
        self.after_call();
        RequestId::new(id)
    }

    /// The answer to a [`Harness::request`], once. `None` if there is none yet.
    pub fn take_answer<A: Message>(&mut self, id: RequestId<A>) -> Option<Result<A, ServiceError>> {
        let answer = self.shell.given.borrow_mut().remove(&id.number)?;
        Answer::new(id.number, into_result(answer)).to(id)
    }

    /// The services of the module that it has said would answer differently, since the last call.
    pub fn take_changes(&mut self) -> Vec<String> {
        self.shell.changed.take().into_iter().collect()
    }

    fn check_provides(&self, service: &str) {
        assert!(
            self.shell.provides(service),
            "the manifest does not provide the service {service}"
        );
    }
}

/// What the module has the shell show.
impl<M: UiModule> Harness<M> {
    /// The dialog that the user sees. If the module has asked for several, it is the oldest.
    #[must_use]
    pub fn dialog(&self) -> Option<Rc<Dialog>> {
        self.shell.dialogs.shown().into_iter().next()
    }

    /// Closes the dialog that the user sees.
    ///
    /// # Panics
    ///
    /// Panics if there is none.
    pub fn answer_dialog(&mut self, choice: DialogChoice) {
        let dialog = self.dialog().expect("there is no dialog");
        if let Some(answer) = self.shell.dialogs.answer(dialog.id, choice) {
            self.shell.requests.finish(answer);
        }
        self.settle();
    }

    /// The commands of this module in the menu that [`Host::show_context_menu`] has opened, by ID. `None` if no menu is
    /// open. Those of other modules are not known here. So with an item that only they have commands for, no menu
    /// opens. If the module has a page with properties for the item, the menu of the shell has an entry for that too.
    #[must_use]
    pub fn menu(&self) -> Option<Vec<String>> {
        let menu = self.shell.context_menus.get()?;
        let commands = menu.groups.iter().flatten();
        Some(commands.map(|command| command.id.clone()).collect())
    }

    /// Chooses a command in the [`Harness::menu`], which closes.
    ///
    /// # Panics
    ///
    /// Panics if no menu is open, if the command is not in it, or as for [`Harness::command`].
    pub fn choose(&mut self, command_id: &str) {
        let menu = self.menu().expect("no menu is open");
        assert!(
            menu.iter().any(|id| id == command_id),
            "there is no {command_id:?} in the menu, but {menu:?}"
        );
        self.command(command_id);
    }

    /// Closes the [`Harness::menu`] without a choice.
    pub fn close_menu(&mut self) {
        self.shell.context_menus.close();
        self.settle();
    }

    /// The pages with properties that this module has for what is selected, by ID. The shell shows one of them if its
    /// panel with properties is open. [`Harness::panel`] shows one here.
    #[must_use]
    pub fn properties_pages(&self) -> Vec<String> {
        let manifest = &self.shell.manifest;
        let pages = properties_pages(&self.shell.selected, std::iter::once(manifest));
        pages.into_iter().map(|page| page.id.clone()).collect()
    }

    /// Whether a panel or page is open, for example after a call of [`Host::show_panel`].
    #[must_use]
    pub fn is_open(&self, panel_id: &str) -> bool {
        let view = self.views.get(panel_id);
        view.is_some_and(|view| view.is_open)
    }

    /// The text of the module in the status line.
    #[must_use]
    pub fn status(&self) -> Option<String> {
        self.shell.status_line.text()
    }

    /// The notifications of the module that the user has not closed.
    #[must_use]
    pub fn notices(&self) -> Vec<Notice> {
        self.shell.status_line.notices()
    }

    /// Closes all notifications. The module can't notice that.
    pub fn close_notices(&mut self) {
        for notice in self.notices() {
            self.shell.status_line.close_notice(notice.id);
        }
    }

    /// The tasks of the module that are not over.
    #[must_use]
    pub fn tasks(&self) -> Vec<Task> {
        self.shell.status_line.tasks()
    }

    /// Cancels one of the [`Harness::tasks`].
    ///
    /// # Panics
    ///
    /// Panics if the user could not do that, or has done it already.
    pub fn cancel_task(&mut self, id: u64) {
        let answer = self.shell.status_line.cancel(id);
        let answer = answer.expect("this task can't be cancelled");
        self.shell.requests.finish(answer);
        self.settle();
    }

    /// A panel or page of the module. It is opened if it was not open yet, also if it is a copy such as
    /// `trend.chart#1`: that is what the shell does after a restart.
    ///
    /// # Panics
    ///
    /// Panics if the manifest has no such panel.
    pub fn panel(&mut self, panel_id: &str) -> TestPanel<'_, M> {
        if !self.is_open(panel_id) {
            self.open(panel_id);
            self.settle();
        }
        TestPanel::new(self, panel_id)
    }

    fn open(&mut self, panel_id: &str) {
        let is_panel = self.shell.panel(panel_id).is_some();
        assert!(
            is_panel || self.shell.has_page(panel_id),
            "the manifest has no panel or page {panel_id:?}"
        );
        if is_panel && !self.shell.panel_states.contains(panel_id) {
            self.shell.panel_states.restore(panel_id, "");
        }
        self.views.entry(panel_id.to_owned()).or_default().open();
    }

    /// Closes a panel. The module is told if it is a copy.
    fn close(&mut self, panel_id: &str) {
        self.focus.take_if(|focus| focus == panel_id);
        let is_copy = self.shell.panel(panel_id).is_some_and(|panel| panel.many);
        if is_copy {
            self.views.remove(panel_id);
            self.module.panel_closed(panel_id, &self.host);
            self.shell.panel_states.close(panel_id);
            self.after_call();
        } else if let Some(view) = self.views.get_mut(panel_id) {
            view.is_open = false;
        }
    }

    /// Opens a panel if needed, and gives it the keyboard focus.
    fn show(&mut self, panel_id: &str) {
        self.open(panel_id);
        self.focus = Some(panel_id.to_owned());
        self.settle();
    }

    /// Follows a call of one of the module's methods other than `ui`.
    fn after_call(&mut self) {
        self.shell.check();
        self.shell.request_redraw();
        self.settle();
    }

    /// Goes on until nothing happens any more.
    fn settle(&mut self) {
        for _ in 0..MAX_FRAMES {
            if !self.frame() {
                return;
            }
        }
    }

    /// Goes on by one frame, as the shell does. Returns whether something has happened.
    fn frame(&mut self) -> bool {
        self.time += FRAME;
        let mut has_drawn = false;
        let open = self.views.iter().filter(|(_, view)| view.is_open);
        let ids: Vec<String> = open.map(|(id, _)| id.clone()).collect();
        for id in ids {
            has_drawn |= self.draw(&id, Vec::new());
        }
        let has_told = self.deliver();
        has_drawn || has_told
    }

    /// Tells the module what it waits for, and shows or closes the panels for which it wants that. Returns whether there was
    /// anything.
    fn deliver(&mut self) -> bool {
        let mut has_told = false;
        if self.shell.take_woken() {
            self.module.woken(&self.host);
            has_told = true;
        }
        let (selection, from) = self.shell.selected.get();
        if self.shell.selected.take_changed() && from != Some(MODULE) {
            self.module.selection_changed(&selection.items, &self.host);
            has_told = true;
        }
        self.shell.ask_later();
        for (caller, message::Answer { id, result }) in self.shell.requests.take_answers() {
            if caller == MODULE {
                let answer = into_result(result);
                self.module.answered(Answer::new(id, answer), &self.host);
            } else {
                self.shell.given.borrow_mut().insert(id, result);
            }
            has_told = true;
        }
        if has_told {
            self.shell.request_redraw();
        }
        for panel_id in self.shell.take_panels_to_show() {
            self.open(&panel_id);
            self.focus = Some(panel_id);
            has_told = true;
        }
        for panel_id in self.shell.take_panels_to_close() {
            // The shell would ask the user first, who can also leave it open.
            if !self.shell.panel_states.is_modified(&panel_id) {
                self.close(&panel_id);
                has_told = true;
            }
        }
        self.shell.check();
        has_told
    }
}

/// A request as another module would make it.
fn call<Q: Message, A>(caller: &str, method: Method<Q, A>, request: &Q) -> ServiceCall {
    ServiceCall {
        caller: caller.to_owned(),
        service: method.service().to_owned(),
        method: method.name().to_owned(),
        payload: request.encode().expect("this can't be a request"),
    }
}

/// The shell provides some services in one version. The other modules are not known here.
fn check_shell_services(manifest: &ModuleManifest) {
    let names = shell_services().map(|own| own.service);
    let mut manifest = manifest.clone();
    manifest
        .requires
        .retain(|required| names.contains(&required.service));
    let resolution = resolve(vec![(manifest, ())], &shell_services());
    if let Some(rejected) = resolution.rejected.first() {
        panic!("the shell would refuse this manifest: {}", rejected.reason);
    }
}

fn into_result(result: AnswerResult) -> Result<Vec<u8>, ServiceError> {
    match result {
        AnswerResult::Done(answer) => Ok(answer),
        AnswerResult::Failed(reason) => Err(ServiceError::new(reason)),
    }
}

#[cfg(test)]
#[path = "testing_tests.rs"]
mod testing_tests;
