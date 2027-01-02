//! Loads panework modules and shows their panels.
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
mod choices;
mod drag;
#[cfg(windows)]
mod dx12;
mod error;
mod frame_times;
mod host_api;
mod input;
mod module;
mod paint;
mod panel;
mod registry;
mod state;
#[cfg(target_os = "linux")]
mod vulkan;

pub use bundle::Trust;
pub use catalogue::{Catalogue, Problem};
pub use choices::{Choices, FoundModule, Usage};
pub use error::HostError;
pub use module::Module;
pub use panel::{Panel, SLOW_FRAME, is_web_address};
pub use pw_abi::commands::StandardCommand;
pub use pw_abi::dialogs::FileFilter;
pub use pw_abi::status_line::NoticeLevel;
pub use pw_rules::{ContextMenu, Dialog, DialogChoice, DialogContent, Notice, Task};
pub use state::StateDir;
