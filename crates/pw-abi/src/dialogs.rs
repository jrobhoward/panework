//! The service `shell.dialogs`, which the shell provides itself. It answers later, so modules call it with
//! [`HostApi::request_service`](crate::HostApi::request_service).
//!
//! Requests and answers are encoded with [`encode`](crate::encode). In every answer, `None` means that the user
//! closed the dialog without choosing anything.

use serde::{Deserialize, Serialize};

/// Name of the service.
pub const SERVICE: &str = "shell.dialogs";
/// Its version. A new method raises the second number, and a change to what is here the first.
pub const VERSION: [u64; 3] = [1, 0, 0];

/// Shows a text with some buttons. Request: [`Question`]. Answer: `Option<u32>`, the index of a button.
pub const ASK: &str = "ask";
/// Lets the user choose a file that exists. Request: [`OpenFile`]. Answer: `Option<String>`, its absolute path.
pub const OPEN_FILE: &str = "open_file";
/// Lets the user choose where to save a file. Request: [`SaveFile`]. Answer: `Option<String>`, the absolute path.
/// The system's dialog has asked about a file that is there already. The module writes the file.
pub const SAVE_FILE: &str = "save_file";

/// Request of [`ASK`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// Title of the dialog.
    pub title: String,
    /// The question or message. It can have several lines.
    pub text: String,
    /// Labels of the buttons, from left to right.
    pub buttons: Vec<String>,
}

/// Request of [`OPEN_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenFile {
    /// Title of the dialog.
    pub title: String,
    /// The kinds of files to choose from. Empty for all files.
    pub filters: Vec<FileFilter>,
}

/// Request of [`SAVE_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFile {
    /// Title of the dialog.
    pub title: String,
    /// The name that is suggested, without a directory. Can be empty.
    pub file_name: String,
    /// The kinds of files to choose from. Empty for all files.
    pub filters: Vec<FileFilter>,
}

/// A kind of files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFilter {
    /// Name to show.
    pub name: String,
    /// The extensions of such files, without a dot in front.
    pub extensions: Vec<String>,
}
