//! Loads modshell modules and shows their panels.
//!
//! [`Catalogue`] finds module bundles, and loads a module when something of it is first used. [`Panel`]
//! shows one of its panels as an egui widget. [`Module::load`] opens a module library directly.
//!
//! A module's failure stays in its panel, which then shows the error.
//!
//! What a module returns is checked before use. This guards against bugs. It is not a sandbox: modules
//! are native code.

mod bundle;
mod canvas;
mod catalogue;
mod dialogs;
mod drag;
mod error;
mod frame_times;
mod host_api;
mod input;
mod module;
mod paint;
mod panel;
mod panel_states;
mod registry;
mod requests;
mod state;
mod status_line;
mod text;
#[cfg(target_os = "linux")]
mod vulkan;

pub use bundle::Trust;
pub use catalogue::{Catalogue, Problem};
pub use dialogs::{Dialog, DialogChoice, DialogContent};
pub use error::HostError;
pub use modshell_abi::commands::StandardCommand;
pub use modshell_abi::dialogs::FileFilter;
pub use modshell_abi::status_line::NoticeLevel;
pub use module::Module;
pub use panel::{Panel, SLOW_FRAME};
pub use state::StateDir;
pub use status_line::{Notice, Task};
