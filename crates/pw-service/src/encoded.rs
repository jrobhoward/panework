use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use crate::{Message, MessageError};

/// An encoded [`Message`], which still has its type.
///
/// Encoding and reading take time if there is a lot, such as a million values. So a thread can do that, and only this is
/// passed to the UI thread or from there. Cheap to clone.
pub struct Encoded<T> {
    bytes: Arc<Vec<u8>>,
    message: PhantomData<fn() -> T>,
}

impl<T: Message> Encoded<T> {
    /// Encodes a message.
    ///
    /// # Errors
    ///
    /// As for [`Message::encode`].
    pub fn new(message: &T) -> Result<Self, MessageError> {
        message.encode().map(Self::from_bytes)
    }

    /// Reads the message.
    ///
    /// # Errors
    ///
    /// As for [`Message::decode`].
    pub fn decode(&self) -> Result<T, MessageError> {
        T::decode(&self.bytes)
    }
}

impl<T> Encoded<T> {
    /// What another module has sent as a message of this type. Only [`Encoded::decode`] finds out whether it is one.
    #[must_use]
    pub fn from_bytes(bytes: impl Into<Arc<Vec<u8>>>) -> Self {
        Self {
            bytes: bytes.into(),
            message: PhantomData,
        }
    }

    /// The bytes, without a copy if there is no other clone.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        Arc::unwrap_or_clone(self.bytes)
    }
}

// Derived, these would ask for the same of the type.
impl<T> Clone for Encoded<T> {
    fn clone(&self) -> Self {
        Self {
            bytes: Arc::clone(&self.bytes),
            message: PhantomData,
        }
    }
}

impl<T> PartialEq for Encoded<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl<T> Eq for Encoded<T> {}

impl<T> fmt::Debug for Encoded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Encoded({} bytes)", self.bytes.len())
    }
}

#[cfg(test)]
#[path = "encoded_tests.rs"]
mod encoded_tests;
