//! What belongs to [`Host::show_context_menu`].

use pw_abi::menus::{SERVICE, SHOW};

use crate::{CallError, Host, Method};

/// The menu for what is selected. The manifest has to list `shell.menus`, version `^1`, in `requires`.
impl Host {
    /// Opens the menu for what is selected in this module, at the pointer. Call it from
    /// [`UiModule::ui`](crate::UiModule::ui), when a widget's `secondary_clicked()` is true, and after
    /// [`Host::set_selection`] with the item that was clicked.
    ///
    /// The menu has the commands that the manifests of all modules list in `context_menus` for the kinds of the
    /// selected items, those of this module first. If there are none, no menu opens. The shell draws it above all
    /// panels, so it can be larger than this one. It closes when something else is selected.
    ///
    /// Without the mouse, Shift+F10 opens the same menu if the selection comes from this module. The module has nothing
    /// to do for that.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotSelected`] if this module has selected nothing, or another one has selected something
    /// since. Returns [`CallError::NotFound`] if no panel of this module is being drawn, or if the service is not in
    /// the module's `requires`. Returns [`CallError::ProviderFailed`] if the user has not clicked in the panel in this
    /// frame.
    pub fn show_context_menu(&self) -> Result<(), CallError> {
        self.call_service(Method::<(), ()>::new(SERVICE, SHOW), &())
    }
}
