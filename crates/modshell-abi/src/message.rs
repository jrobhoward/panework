//! IDs and requests of the messages the host sends to a module through `call_raw`.

use serde::{Deserialize, Serialize};

/// Hands over the host function table. Request: the bytes of a [`HostApi`](crate::HostApi).
/// Response: empty.
pub const ATTACH: u32 = 1;
/// Draws one frame of a panel. Request: [`FrameIn`](crate::FrameIn).
/// Response: [`FrameOut`](crate::FrameOut).
pub const FRAME: u32 = 2;
/// Calls a service the module provides. Request: [`ServiceRequest`]. Response: the service's bytes.
pub const SERVICE: u32 = 3;
/// Runs a command the module contributes. Request: [`CommandRequest`]. Response: empty.
pub const COMMAND: u32 = 4;
/// Asks for the module's state. Request: empty. Response: bytes only the module understands.
pub const SAVE_STATE: u32 = 5;
/// Gives back bytes from an earlier [`SAVE_STATE`]. Response: empty.
pub const RESTORE_STATE: u32 = 6;
/// Tells a module that a service in its `requires` changed, or that its provider failed. Request:
/// [`ServiceChange`]. Response: empty. A module may not know this message.
pub const SERVICE_CHANGED: u32 = 7;
/// Tells a module what is selected now, unless it selected that itself. Request: [`Selection`].
/// Response: empty. A module may not know this message.
pub const SELECTION_CHANGED: u32 = 8;

/// Request of [`SERVICE`], and of [`HostApi::call_service`](crate::HostApi::call_service).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceRequest {
    /// Name of the service, such as `notes.store`.
    pub service: String,
    /// Name of the method within the service.
    pub method: String,
    /// Argument, in a format the service defines.
    #[serde(with = "serde_bytes")]
    pub payload: Vec<u8>,
}

/// Request of [`COMMAND`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRequest {
    /// ID of the command, from the module's manifest.
    pub command_id: String,
}

/// Request of [`SERVICE_CHANGED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceChange {
    /// Name of the service.
    pub service: String,
}

/// Request of [`SELECTION_CHANGED`], and of [`HostApi::set_selection`](crate::HostApi::set_selection).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    /// What is selected. Empty if nothing is.
    pub items: Vec<SelectionItem>,
}

/// Something that the user selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionItem {
    /// What it is, such as `notes.note`. The module that selects such items defines the name.
    pub kind: String,
    /// The item, in a format that belongs to the kind.
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}
