//! The service `shell.commands`, which the shell provides itself: commands that many panels have, such as Undo. The
//! shell has their menu items and keys, and passes them on to the panel that the user works in.
//!
//! Requests are encoded with [`encode`](crate::encode).
//!
//! Save is not among them. A panel that is marked as modified with
//! [`HostApi::set_panel`](crate::HostApi::set_panel) can be saved, with
//! [`SAVE_PANEL`](crate::message::SAVE_PANEL).

use serde::{Deserialize, Serialize};

/// Name of the service.
pub const SERVICE: &str = "shell.commands";
/// Its version. A new method or command raises the second number, and a change to what is here the first.
pub const VERSION: [u64; 3] = [1, 2, 0];

/// Says which commands a panel of the calling module can do at the moment. Request: [`AvailableCommands`]. Response:
/// empty. It is for [`HostApi::call_service`](crate::HostApi::call_service).
pub const SET_AVAILABLE: &str = "set_available";
/// Closes the tab of a panel of the calling module after the frame, as if the user had done that. Request: [`ClosePanel`].
/// Response: empty. Since version 1.2 of the service.
pub const CLOSE_PANEL: &str = "close_panel";

/// A command that many panels have.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new variant raises the version of the service, and the shell sends only what a module has offered"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandardCommand {
    /// Takes back the last change.
    Undo,
    /// Makes a change again that was taken back.
    Redo,
    /// Searches in the panel, for example by showing a field for the text.
    Find,
    /// Lets the user choose a new place for what the panel shows, and saves it there. Since version 1.1 of the service.
    SaveAs,
}

/// Request of [`SET_AVAILABLE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvailableCommands {
    /// ID of a panel of the calling module. A copy has to be open.
    pub panel_id: String,
    /// All commands that it can do. Replaces what was said before.
    pub commands: Vec<StandardCommand>,
}

/// Request of [`CLOSE_PANEL`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosePanel {
    /// ID of a panel of the calling module. A copy has to be open.
    pub panel_id: String,
}

/// Request of [`STANDARD_COMMAND`](crate::message::STANDARD_COMMAND).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelCommand {
    /// ID of the panel.
    pub panel_id: String,
    /// What to do in it.
    pub command: StandardCommand,
}
