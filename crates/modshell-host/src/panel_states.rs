use std::cell::RefCell;
use std::collections::BTreeMap;

use modshell_abi::commands::StandardCommand;
use modshell_manifest::PanelInfo;

use crate::text::shorten;

/// Most copies of one panel. More are a mistake, such as one that is opened in every frame.
const MAX_COPIES: u32 = 100;

/// What modules say about their panels, by panel ID. It also says which copies are open, of panels that can be
/// open several times.
#[derive(Debug, Default)]
pub(crate) struct PanelStates(RefCell<BTreeMap<String, State>>);

#[derive(Debug, Default, PartialEq, Eq)]
struct State {
    /// Empty for the one in the manifest.
    title: String,
    modified: bool,
    /// What the panel can do at the moment, without duplicates.
    commands: Vec<StandardCommand>,
}

impl PanelStates {
    /// Makes a new copy and returns its ID. `None` if there are too many.
    pub(crate) fn open(&self, panel: &PanelInfo) -> Option<String> {
        let mut states = self.0.borrow_mut();
        let mut ids = (1..=MAX_COPIES).map(|number| panel.copy_id(number));
        let id = ids.find(|id| !states.contains_key(id))?;
        states.insert(id.clone(), State::default());
        Some(id)
    }

    /// Notes a panel that is open since an earlier run, with the title that it had.
    pub(crate) fn restore(&self, panel_id: &str, title: &str) {
        self.set(panel_id, title, false);
    }

    /// Whether anything is known about the panel. Always the case for a copy that is open.
    pub(crate) fn contains(&self, panel_id: &str) -> bool {
        self.0.borrow().contains_key(panel_id)
    }

    /// Returns whether that changed anything.
    pub(crate) fn set(&self, panel_id: &str, title: &str, modified: bool) -> bool {
        // It comes from a module, so it can be anything.
        let title = shorten(title.trim());
        let mut states = self.0.borrow_mut();
        let state = states.entry(panel_id.to_owned()).or_default();
        let has_changed = state.title != title || state.modified != modified;
        state.title = title;
        state.modified = modified;
        has_changed
    }

    /// Notes what a panel can do. Returns whether that changed anything.
    pub(crate) fn set_commands(&self, panel_id: &str, commands: &[StandardCommand]) -> bool {
        use StandardCommand::{Find, Redo, Undo};
        // The list comes from a module, so it can be long.
        let known = [Undo, Redo, Find].into_iter();
        let commands: Vec<_> = known.filter(|known| commands.contains(known)).collect();
        let mut states = self.0.borrow_mut();
        let state = states.entry(panel_id.to_owned()).or_default();
        let has_changed = state.commands != commands;
        state.commands = commands;
        has_changed
    }

    pub(crate) fn can_run(&self, panel_id: &str, command: StandardCommand) -> bool {
        let states = self.0.borrow();
        let state = states.get(panel_id);
        state.is_some_and(|state| state.commands.contains(&command))
    }

    /// The title that the module has set, if any.
    pub(crate) fn title(&self, panel_id: &str) -> Option<String> {
        let states = self.0.borrow();
        let title = &states.get(panel_id)?.title;
        (!title.is_empty()).then(|| title.clone())
    }

    pub(crate) fn is_modified(&self, panel_id: &str) -> bool {
        let states = self.0.borrow();
        states.get(panel_id).is_some_and(|state| state.modified)
    }

    /// The panels with changes that are not saved.
    pub(crate) fn modified(&self) -> Vec<String> {
        let states = self.0.borrow();
        let modified = states.iter().filter(|(_, state)| state.modified);
        modified.map(|(id, _)| id.clone()).collect()
    }

    pub(crate) fn close(&self, panel_id: &str) {
        self.0.borrow_mut().remove(panel_id);
    }
}

#[cfg(test)]
#[path = "panel_states_tests.rs"]
mod panel_states_tests;
