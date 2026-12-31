//! Tests of a module without the shell, with the feature `testing`.
//!
//! A [`Harness`] runs a module in the process of the test. It needs no library and opens no window. Turn the feature on
//! for tests only:
//!
//! ```toml
//! [dev-dependencies]
//! modshell-sdk = { version = "0.1", features = ["testing"] }
//! ```
//!
//! ```ignore
//! let mut test = Harness::<Search>::new(include_str!("../module.json"));
//! test.serve("notes.store", |_method, _request| Ok(notes()));
//!
//! let mut panel = test.panel("search.results");
//! panel.click("Search the notes");
//! panel.type_text("milk");
//!
//! assert!(panel.shows("1 of 3 notes"));
//! ```
//!
//! It works like the shell where a module can notice it. Input takes the same way to the module, a panel is drawn for
//! the same reasons only, and calls are refused for the same reasons. So a test can find a panel that is not drawn again
//! after a change, or a service that is missing in the manifest.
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

use modshell_abi::ABI_VERSION;
use modshell_abi::message::{Answer, AnswerResult};
use modshell_manifest::ModuleManifest;

pub use self::panel::TestPanel;
use self::panel::View;
pub use self::screen::Widget;
use self::shell::Shell;
use crate::{Host, RequestId, ServiceError, StateError, UiModule};

/// The time between two frames, in seconds.
const FRAME: f64 = 1.0 / 60.0;
/// How many frames the harness waits for a panel to come to rest. Some never do, such as one with an animation.
const MAX_FRAMES: usize = 60;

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
}

impl<M> fmt::Debug for Harness<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Harness")
            .field("module", &self.shell.manifest.id)
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}

impl<M: UiModule> Harness<M> {
    /// Starts the module. `manifest` is the text of its `module.json`.
    ///
    /// # Panics
    ///
    /// Panics if the shell would not accept the manifest.
    #[must_use]
    pub fn new(manifest: &str) -> Self {
        let manifest = ModuleManifest::parse(manifest.as_bytes());
        let manifest = manifest.expect("the shell would refuse this manifest");
        assert_eq!(
            manifest.abi, ABI_VERSION,
            "the manifest is for another version of the shell's contract"
        );
        let shell = Shell::new(manifest);
        Self {
            module: M::default(),
            host: Host::new(shell.table()),
            shell,
            views: BTreeMap::new(),
            focus: None,
            modifiers: 0,
            time: 0.0,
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

    /// Answers for a service of another module. `answer` gets the method and the request.
    ///
    /// Without this, a call fails as if the other module had failed, and a request goes on waiting.
    ///
    /// # Panics
    ///
    /// Panics if the service is not in the manifest's `requires`, since the shell would refuse all calls.
    pub fn serve(
        &mut self,
        service: &str,
        answer: impl FnMut(&str, &[u8]) -> Result<Vec<u8>, ServiceError> + 'static,
    ) {
        assert!(
            self.shell.requires(service),
            "the manifest does not require the service {service}"
        );
        self.shell.serve(service, Box::new(answer));
    }

    /// Tells the module that a service would answer differently now.
    pub fn service_changed(&mut self, service: &str) {
        self.module.service_changed(service, &self.host);
        self.after_call();
    }

    /// Runs a command of the module, as if it was chosen in a menu. If the manifest names a panel for it, that one is
    /// shown and gets the keyboard focus.
    ///
    /// # Panics
    ///
    /// Panics if the manifest has no such command.
    pub fn command(&mut self, command_id: &str) {
        let mut commands = self.shell.manifest.contributes.commands.iter();
        let command = commands.find(|command| command.id == command_id);
        let command = command.expect("the manifest has no such command");
        self.module.command(command_id, &self.host);
        self.after_call();
        if let Some(panel_id) = &command.panel {
            self.show(panel_id);
        }
    }

    /// A panel or settings page of the module. It is opened if it was not open yet, also if it is a copy such as
    /// `trend.chart#1`: that is what the shell does after a restart.
    ///
    /// # Panics
    ///
    /// Panics if the manifest has no such panel.
    pub fn panel(&mut self, panel_id: &str) -> TestPanel<'_, M> {
        if !self.views.contains_key(panel_id) {
            self.open(panel_id);
            self.settle();
        }
        TestPanel::new(self, panel_id)
    }

    fn open(&mut self, panel_id: &str) {
        let is_panel = self.shell.panel(panel_id).is_some();
        assert!(
            is_panel || self.shell.has_page(panel_id),
            "the manifest has no panel or settings page {panel_id:?}"
        );
        if is_panel {
            let mut panels = self.shell.panels.borrow_mut();
            panels.entry(panel_id.to_owned()).or_default();
        }
        self.views.entry(panel_id.to_owned()).or_default();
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
        let ids: Vec<String> = self.views.keys().cloned().collect();
        for id in ids {
            has_drawn |= self.draw(&id, Vec::new());
        }
        let has_told = self.deliver();
        has_drawn || has_told
    }

    /// Tells the module what it waits for, and shows the panels that it wants to have shown. Returns whether there was
    /// anything.
    fn deliver(&mut self) -> bool {
        let mut has_told = false;
        if self.shell.take_woken() {
            self.module.woken(&self.host);
            has_told = true;
        }
        self.shell.ask_later();
        for Answer { id, result } in self.shell.take_answers() {
            let answer = match result {
                AnswerResult::Done(answer) => Ok(answer),
                AnswerResult::Failed(reason) => Err(ServiceError::new(reason)),
            };
            self.module.answered(RequestId(id), answer, &self.host);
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
        self.shell.check();
        has_told
    }
}

#[cfg(test)]
#[path = "testing_tests.rs"]
mod testing_tests;
