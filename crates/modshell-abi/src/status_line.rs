//! The service `shell.status`, which the shell provides itself: a status line, progress of long tasks, and
//! notifications.
//!
//! Requests and answers are encoded with [`encode`](crate::encode). [`START_TASK`] is for
//! [`HostApi::request_service`](crate::HostApi::request_service), since its answer comes when the task is over. All
//! others are for [`HostApi::call_service`](crate::HostApi::call_service), and their response is empty.

use serde::{Deserialize, Serialize};

/// Name of the service.
pub const SERVICE: &str = "shell.status";
/// Its version. A new method raises the second number, and a change to what is here the first.
pub const VERSION: [u64; 3] = [1, 0, 0];

/// Sets the text of the status line, which all modules share. Request: `String`. An empty one takes away the text of
/// this module, but not that of another one.
pub const SET_TEXT: &str = "set_text";
/// Shows a notification. Request: [`NewNotice`].
pub const NOTIFY: &str = "notify";
/// Shows that a task is under way. Request: [`NewTask`]. Answer: `bool`, whether the user has cancelled it. The ID of
/// the request is the one of the task. The task stays there until [`END_TASK`], also after it was cancelled.
pub const START_TASK: &str = "start_task";
/// Says how far a task is. Request: [`TaskUpdate`].
pub const UPDATE_TASK: &str = "update_task";
/// Takes a task away, since it is done or has stopped. Request: `u64`, the ID of the task.
pub const END_TASK: &str = "end_task";

/// Request of [`NOTIFY`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewNotice {
    /// How long it stays.
    pub level: NoticeLevel,
    /// The text. It can have several lines.
    pub text: String,
}

/// How much a notification matters.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new variant changes the wire format, which is an ABI change"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeLevel {
    /// Good to know. It goes away by itself.
    Info,
    /// The user should see it. It stays until they close it.
    Warning,
}

/// Request of [`START_TASK`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTask {
    /// What is being done, such as "Loading".
    pub title: String,
    /// Whether to show a button that cancels it.
    pub can_cancel: bool,
}

/// Request of [`UPDATE_TASK`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskUpdate {
    /// ID of the task.
    pub id: u64,
    /// How far it is in words, such as "3 of 10 files". Can be empty.
    pub text: String,
    /// The part that is done, from 0 to 1. `None` if that is not known.
    pub progress: Option<f32>,
}
