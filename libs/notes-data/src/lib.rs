//! What the module for notes says to others.
//!
//! It provides the service [`SERVICE`] with the methods [`LIST`] and [`SELECT`], and reports that it has changed whenever
//! a note has. Notes also travel with the shell's selection and with drags, as the kind [`NOTE`].
//!
//! Everything is encoded as JSON. So a note can get more fields without a new major version of the service. This is also
//! the example of a service that does not use the format of the SDK.
#![forbid(unsafe_code)]

use pw_service::Method;
pub use pw_service::{Message, MessageError};
use serde::{Deserialize, Serialize};

/// Name of the service.
pub const SERVICE: &str = "notes.store";
/// Method that returns all notes, in the order of the list.
pub const LIST: Method<(), NoteList> = Method::new(SERVICE, "list");
/// Method that selects a note. It is an error if there is none with this ID.
pub const SELECT: Method<NoteId, Done> = Method::new(SERVICE, "select");

/// Kind of a selected or dragged note. Its data is a [`NoteId`].
pub const NOTE: &str = "notes.note";

/// The answer to [`LIST`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoteList {
    /// All notes.
    pub notes: Vec<Note>,
}

/// One note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Unique, and not used again while the note exists.
    pub id: u64,
    /// Its first line with text, or a substitute. Two notes can have the same.
    pub title: String,
    /// The whole text, with the title.
    pub text: String,
}

/// Says which note is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoteId(pub u64);

/// The answer to [`SELECT`], which is `null` in JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done;

macro_rules! json {
    ($($message:ty),*) => { $(
        impl Message for $message {
            fn encode(&self) -> Result<Vec<u8>, MessageError> {
                serde_json::to_vec(self).map_err(|_| MessageError::Unwritable)
            }

            fn decode(bytes: &[u8]) -> Result<Self, MessageError> {
                serde_json::from_slice(bytes).map_err(|_| MessageError::Unreadable)
            }
        }
    )* };
}

json!(NoteList, NoteId, Done);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod lib_tests;
