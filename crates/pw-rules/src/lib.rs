//! What panework allows its modules: requests, dialogs, tasks, notifications, titles of panels, keys, the selection,
//! and menus and properties for it.
//!
//! The shell uses it, and so does the harness for tests of modules in `panework`. So both refuse the same things.
//! Nothing here draws anything or calls a module.
#![forbid(unsafe_code)]

mod dialogs;
mod menus;
mod panel_states;
mod properties;
mod requests;
mod selected;
mod status_line;
mod taken_keys;
mod text;

use pw_abi::{commands, dialogs as dialogs_abi, menus as menus_abi, status_line as status_abi};
use pw_manifest::Provided;
use semver::Version;

pub use crate::dialogs::{Dialog, DialogChoice, DialogContent, Dialogs};
pub use crate::menus::{ContextMenu, ContextMenus, Drawing, is_click};
pub use crate::panel_states::PanelStates;
pub use crate::properties::properties_pages;
pub use crate::requests::{Provider, Requests};
pub use crate::selected::{Selected, read_drag};
pub use crate::status_line::{Notice, Outcome, Refusal, StatusLine, Task, over};
pub use crate::taken_keys::taken_keys;
pub use crate::text::{one_line, shorten};

/// The services that the shell provides itself.
#[must_use]
pub fn shell_services() -> [Provided; 4] {
    let services = [
        (dialogs_abi::SERVICE, dialogs_abi::VERSION),
        (status_abi::SERVICE, status_abi::VERSION),
        (commands::SERVICE, commands::VERSION),
        (menus_abi::SERVICE, menus_abi::VERSION),
    ];
    services.map(|(service, [major, minor, patch])| {
        Provided::new(service, Version::new(major, minor, patch))
    })
}
