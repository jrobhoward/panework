//! IDs and requests of the messages the host sends to a module through `call_raw`.

use serde::{Deserialize, Serialize};

/// Hands over the host function table. Request: the bytes of a [`HostApi`](crate::HostApi).
/// Response: empty.
pub const ATTACH: u32 = 1;
/// Draws one frame of a panel. Request: [`FrameIn`](crate::FrameIn).
/// Response: [`FrameOut`](crate::FrameOut).
pub const FRAME: u32 = 2;
/// Calls a service the module provides. Request: [`ServiceCall`]. Response: the service's bytes.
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
/// Tells a module that something is dragged over the panel, or dropped on it, whose [`FRAME`] comes right
/// after this. It counts for that frame only. Request: [`Drag`]. Response: empty. A module may not know
/// this message, and then accepts nothing.
pub const DRAG: u32 = 9;
/// Tells a module that the drag it started has ended. Request: [`DragEnd`]. Response: empty.
pub const DRAG_ENDED: u32 = 10;
/// Asks a module to save the changes in a panel that it marked as modified. Request: [`PanelRequest`].
/// Response: empty. The module takes the mark away with [`HostApi::set_panel`](crate::HostApi::set_panel)
/// once they are saved. An error is shown to the user.
pub const SAVE_PANEL: u32 = 11;
/// Tells a module that a copy of a panel was closed for good, so that it can forget what belongs to it.
/// Its ID can be used again for a new copy. Request: [`PanelRequest`]. Response: empty.
pub const PANEL_CLOSED: u32 = 12;
/// Tells a module that the shell closes. Its state was saved right before. Request: empty. Response: empty.
/// A module may not know this message.
pub const CLOSING: u32 = 13;
/// Calls a service the module provides, which can answer later. Request: [`Request`]. Response: empty. The
/// answer goes to [`HostApi::answer`](crate::HostApi::answer), during this call or at any time after it. An
/// error counts as the answer. A module may not know this message.
pub const REQUEST: u32 = 14;
/// Brings the answer to a request that the module made with
/// [`HostApi::request_service`](crate::HostApi::request_service). Request: [`Answer`]. Response: empty.
pub const ANSWER: u32 = 15;
/// Tells a module that it has called [`HostApi::request_repaint`](crate::HostApi::request_repaint), perhaps on
/// another thread. It comes even if none of its panels can be seen. Request: empty. Response: empty. A module
/// may not know this message.
pub const WOKEN: u32 = 16;
/// Has a panel do a standard command, such as Undo, that the module offered with
/// [`SET_AVAILABLE`](crate::commands::SET_AVAILABLE). Request: [`PanelCommand`](crate::commands::PanelCommand).
/// Response: empty.
pub const STANDARD_COMMAND: u32 = 17;
/// Has a module open a file that the user has chosen, of a kind that is in its manifest. Request: [`OpenFile`].
/// Response: [`Opened`].
pub const OPEN_FILE: u32 = 18;

/// Kinds of items that don't belong to a module. Any module can offer and accept them.
pub mod kind {
    /// Text, in UTF-8.
    pub const TEXT: &str = "text";
    /// The absolute path of a file or directory, in UTF-8. The shell offers it for files from the desktop.
    pub const FILE: &str = "file";
}

/// Request of [`HostApi::call_service`](crate::HostApi::call_service) and
/// [`HostApi::request_service`](crate::HostApi::request_service).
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

impl ServiceRequest {
    /// What the provider gets, when this comes from the module with the ID `caller`.
    #[must_use]
    pub fn from_module(self, caller: &str) -> ServiceCall {
        let Self {
            service,
            method,
            payload,
        } = self;
        ServiceCall {
            caller: caller.to_owned(),
            service,
            method,
            payload,
        }
    }
}

/// Request of [`SERVICE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceCall {
    /// ID of the module that calls. It comes from the shell, which takes it from the manifest.
    pub caller: String,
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

/// Request of [`SAVE_PANEL`] and [`PANEL_CLOSED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelRequest {
    /// ID of the panel, as in [`FrameIn`](crate::FrameIn).
    pub panel_id: String,
}

/// Request of [`OPEN_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenFile {
    /// The absolute path of the file.
    pub path: String,
}

/// Response of [`OPEN_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    /// Why the module has not opened the file, as text for the user. `None` if it has.
    pub refused: Option<String>,
}

/// Request of [`HostApi::set_panel`](crate::HostApi::set_panel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelState {
    /// ID of a panel of the calling module.
    pub panel_id: String,
    /// Title of the tab. Empty for the one in the manifest.
    pub title: String,
    /// Whether the panel has changes that are not saved.
    pub modified: bool,
}

/// Request of [`REQUEST`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// Says which request an [`Answer`] belongs to.
    pub id: u64,
    /// Who asks, and for what.
    pub call: ServiceCall,
}

/// Request of [`ANSWER`] and [`HostApi::answer`](crate::HostApi::answer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// ID of the request.
    pub id: u64,
    /// The answer itself.
    pub result: AnswerResult,
}

/// How a request ended.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new variant changes the wire format, which is an ABI change"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnswerResult {
    /// The answer, in a format the service defines.
    Done(#[serde(with = "serde_bytes")] Vec<u8>),
    /// Why there is no answer, as text for the user.
    Failed(String),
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

/// Request of [`HostApi::start_drag`](crate::HostApi::start_drag).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DragStart {
    /// What to show at the pointer.
    pub label: String,
    /// What is dragged. Several items can be the same thing in different forms.
    pub items: Vec<SelectionItem>,
}

/// Request of [`DRAG`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drag {
    /// Where the pointer is, in logical points from the panel's top-left corner.
    pub pos: [f32; 2],
    /// The kinds of the items.
    pub kinds: Vec<String>,
    /// The items, once they are dropped here.
    pub dropped: Option<Vec<SelectionItem>>,
}

/// Request of [`DRAG_ENDED`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DragEnd {
    /// Whether a panel took the items.
    pub accepted: bool,
}
