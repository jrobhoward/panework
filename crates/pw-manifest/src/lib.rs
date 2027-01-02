//! The `module.json` format, which says what a module adds to the shell.
//!
//! [`ModuleManifest::parse`] reads and checks one manifest. [`resolve`] then decides which modules of
//! a set can be used together, and in which order.
#![forbid(unsafe_code)]

mod error;
mod manifest;
mod resolve;
mod shortcut;

pub use error::{ManifestError, Rejection};
pub use manifest::{
    Command, ContextMenuItem, Contributions, Dock, FileKind, Fit, MenuItem, ModuleManifest,
    PanelInfo, PropertiesPage, Provided, Requirement, SettingsPage,
};
pub use resolve::{Rejected, Resolution, resolve};
pub use shortcut::{Shortcut, ShortcutError};

/// The `manifest_version` that this crate reads.
pub const MANIFEST_VERSION: u32 = 1;
