//! The service `shell.menus`, which the shell provides itself: a menu with commands for what is selected.
//!
//! Modules put commands into these menus with `context_menus` in their manifests. So the menu for an item has the
//! commands of all modules that know its kind. The shell draws it above all panels, so that it is not cut off.

/// Name of the service.
pub const SERVICE: &str = "shell.menus";
/// Its version. A new method raises the second number, and a change to what is here the first.
pub const VERSION: [u64; 3] = [1, 0, 0];

/// Opens the menu for what is selected, at the pointer. Request and response: empty. It is for
/// [`HostApi::call_service`](crate::HostApi::call_service).
///
/// The module calls it while it draws the panel, in the frame in which the panel got the click, and after it has
/// selected what was clicked with [`HostApi::set_selection`](crate::HostApi::set_selection).
pub const SHOW: &str = "show";
