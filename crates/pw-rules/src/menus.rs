use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pw_abi::menus::{SERVICE, SHOW};
use pw_abi::message::ServiceCall;
use pw_abi::{UiEvent, decode, status};
use pw_manifest::{Command, ModuleManifest};

use crate::properties::properties_pages;
use crate::selected::Selected;
use crate::status_line::Refusal;
use crate::text::shorten;

/// A menu with commands for what is selected.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ContextMenu {
    /// Tells it apart from all others.
    pub id: u64,
    /// ID of the panel or page that it was opened in.
    pub panel_id: String,
    /// The commands, with those of each module together. The module that the panel belongs to comes first. None of the
    /// groups is empty.
    pub groups: Vec<Vec<Command>>,
    /// Whether a module has a page with the properties of what is selected. The menu leads to it then.
    pub has_properties: bool,
}

/// The panel that a module is drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::exhaustive_structs,
    reason = "the shell and the harness make it"
)]
pub struct Drawing {
    pub panel_id: String,
    /// Whether the user has pressed or released a button of the mouse in it in this frame, see [`is_click`], or has a
    /// finger on it. A long touch stands for the other button, and there is no event when it has been long enough.
    pub was_clicked: bool,
}

/// The menu that is open, if there is one. Modules are meant by their index.
#[derive(Debug, Default)]
pub struct ContextMenus {
    /// The menu, and the module that its panel belongs to.
    open: RefCell<Option<(usize, Rc<ContextMenu>)>>,
    last_id: Cell<u64>,
}

impl ContextMenus {
    /// Answers a call of a module, which is drawing that panel. Returns whether a menu has opened or closed.
    pub fn call<'a>(
        &self,
        caller: usize,
        call: &ServiceCall,
        drawing: Option<Drawing>,
        selected: &Selected,
        manifests: impl Iterator<Item = &'a ModuleManifest>,
    ) -> Result<bool, Refusal> {
        if call.method != SHOW {
            let method = shorten(&call.method);
            return refuse(
                status::PROVIDER_FAILED,
                format!("no method {SERVICE}/{method}"),
            );
        }
        decode::<()>(&call.payload)?;
        let Some(drawing) = drawing else {
            return refuse(
                status::NOT_FOUND,
                "it wants a menu without drawing a panel".to_owned(),
            );
        };
        // Otherwise a module could open it again in every frame, and nobody would get rid of it.
        if !drawing.was_clicked {
            return refuse(
                status::PROVIDER_FAILED,
                "it wants a menu, but nobody has clicked".to_owned(),
            );
        }
        self.open(caller, &drawing.panel_id, selected, manifests)
    }

    /// Opens the menu for what a module has selected, in place of another one. Returns whether a menu has opened or
    /// closed. There is none if no module has a command or a page with properties for it.
    pub fn open<'a>(
        &self,
        module: usize,
        panel_id: &str,
        selected: &Selected,
        manifests: impl Iterator<Item = &'a ModuleManifest>,
    ) -> Result<bool, Refusal> {
        // What is selected elsewhere can't be seen in this panel.
        if !selected.is_from(module) {
            return refuse(
                status::NOT_SELECTED,
                "it wants a menu, but has selected nothing".to_owned(),
            );
        }
        let manifests: Vec<&ModuleManifest> = manifests.collect();
        let has_properties = !properties_pages(selected, manifests.iter().copied()).is_empty();
        let groups = manifests
            .iter()
            .map(|manifest| commands(manifest, selected));
        let mut groups: Vec<_> = groups.enumerate().collect();
        groups.sort_by_key(|(index, _)| *index != module);
        let groups = groups.into_iter().map(|(_, commands)| commands);
        let groups: Vec<_> = groups.filter(|commands| !commands.is_empty()).collect();
        if groups.is_empty() && !has_properties {
            return Ok(self.close());
        }
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        let menu = ContextMenu {
            id,
            panel_id: panel_id.to_owned(),
            groups,
            has_properties,
        };
        self.open.replace(Some((module, Rc::new(menu))));
        Ok(true)
    }

    pub fn get(&self) -> Option<Rc<ContextMenu>> {
        let open = self.open.borrow();
        open.as_ref().map(|(_, menu)| Rc::clone(menu))
    }

    /// Closes the menu, since the user wants that, or since something else is selected now. Returns whether there was
    /// one.
    pub fn close(&self) -> bool {
        self.open.take().is_some()
    }

    /// Closes the menu of a module that failed. Returns whether there was one.
    pub fn module_failed(&self, module: usize) -> bool {
        let mut open = self.open.borrow_mut();
        open.take_if(|(owner, _)| *owner == module).is_some()
    }
}

/// Whether this input can lead to a menu.
pub fn is_click(event: &UiEvent) -> bool {
    matches!(event, UiEvent::PointerButton { .. })
}

/// The commands that a module has for what is selected, each one once.
fn commands(manifest: &ModuleManifest, selected: &Selected) -> Vec<Command> {
    let contributes = &manifest.contributes;
    let items = contributes.context_menus.iter();
    let items = items.filter(|item| selected.has(&item.kind));
    let mut found: Vec<Command> = Vec::new();
    for item in items {
        let mut commands = contributes.commands.iter();
        if let Some(command) = commands.find(|command| command.id == item.command)
            && !found.contains(command)
        {
            found.push(command.clone());
        }
    }
    found
}

fn refuse<T>(code: i32, reason: String) -> Result<T, Refusal> {
    Err(Refusal { code, reason })
}

#[cfg(test)]
#[path = "menus_tests.rs"]
mod menus_tests;
