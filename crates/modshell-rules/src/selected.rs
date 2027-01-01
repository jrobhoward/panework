use std::cell::{Cell, RefCell};

use modshell_abi::decode;
use modshell_abi::message::{DragStart, Selection};

/// Largest selection, in bytes, since it is copied to every loaded module. Also the limit for a drag.
const MAX_SIZE: usize = 1024 * 1024;

/// What is selected. Modules are meant by their index.
#[derive(Debug, Default)]
pub struct Selected {
    /// The selection, and the module that said so last.
    current: RefCell<(Selection, Option<usize>)>,
    /// Whether the modules don't know it yet.
    has_changed: Cell<bool>,
}

impl Selected {
    /// Replaces the selection. Returns whether that changed anything. The error says what is wrong with it.
    pub fn set(&self, caller: usize, selection: &[u8]) -> Result<bool, String> {
        let selection: Selection = read(selection)?;
        let mut current = self.current.borrow_mut();
        let is_own = current.1 == Some(caller);
        // Modules may say in every frame what is selected in them, or that nothing is.
        if (is_own && current.0 == selection) || (!is_own && selection.items.is_empty()) {
            return Ok(false);
        }
        *current = (selection, Some(caller));
        self.has_changed.set(true);
        Ok(true)
    }

    /// The selection, and the module that it comes from.
    pub fn get(&self) -> (Selection, Option<usize>) {
        self.current.borrow().clone()
    }

    pub fn is_empty(&self) -> bool {
        self.current.borrow().0.items.is_empty()
    }

    /// Whether something is selected, and this module said so last.
    pub fn is_from(&self, module: usize) -> bool {
        let current = self.current.borrow();
        current.1 == Some(module) && !current.0.items.is_empty()
    }

    /// Whether an item of this kind is selected.
    pub fn has(&self, kind: &str) -> bool {
        let current = self.current.borrow();
        current.0.items.iter().any(|item| item.kind == kind)
    }

    /// Whether the modules don't know the selection yet.
    pub fn has_changed(&self) -> bool {
        self.has_changed.get()
    }

    /// Like [`Selected::has_changed`]. The caller tells them now.
    pub fn take_changed(&self) -> bool {
        self.has_changed.take()
    }

    /// Clears what a failed module has selected.
    pub fn module_failed(&self, module: usize) {
        let mut current = self.current.borrow_mut();
        if current.1 == Some(module) && !current.0.items.is_empty() {
            current.0.items.clear();
            self.has_changed.set(true);
        }
    }
}

/// Reads what a module starts to drag. The error says what is wrong with it.
pub fn read_drag(drag: &[u8]) -> Result<DragStart, String> {
    read(drag)
}

fn read<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() > MAX_SIZE {
        return Err(format!("it is too large, with {} bytes", bytes.len()));
    }
    decode(bytes).map_err(|error| format!("it can't be read: {error}"))
}

#[cfg(test)]
#[path = "selected_tests.rs"]
mod selected_tests;
