use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

/// Something that modules send each other: a request, an answer, or the data of a selected item.
///
/// It is encoded with `postcard`, which does not describe itself: adding, removing or reordering a field or an enum
/// variant changes the format. So a change of such a type needs a new major version of the service.
///
/// For most types, `impl Message for MyType {}` is enough. Another format is possible with other functions for
/// [`Message::encode`] and [`Message::decode`]. Two types have one: a [`String`] is its UTF-8 bytes, and `()` is
/// nothing at all. Reading `()` ignores what is there.
pub trait Message: Serialize + DeserializeOwned {
    /// Encodes it.
    ///
    /// # Errors
    ///
    /// Returns [`MessageError::Unwritable`] if the type has something that the format does not know, such as
    /// `#[serde(flatten)]`.
    fn encode(&self) -> Result<Vec<u8>, MessageError> {
        postcard::to_stdvec(self).map_err(|_| MessageError::Unwritable)
    }

    /// Reads what [`Message::encode`] returned.
    ///
    /// # Errors
    ///
    /// Returns [`MessageError`] if this is something else, or if it does not keep to what the type promises.
    fn decode(bytes: &[u8]) -> Result<Self, MessageError> {
        let (message, rest): (Self, _) =
            postcard::take_from_bytes(bytes).map_err(|_| MessageError::Unreadable)?;
        if !rest.is_empty() {
            return Err(MessageError::Unreadable);
        }
        message.check()?;
        Ok(message)
    }

    /// Whether it keeps to what the type promises, such as an order or a limit. It comes from another module, which can
    /// have mistakes, so whoever reads it should not have to think of that. By default, everything is fine.
    ///
    /// # Errors
    ///
    /// Returns [`MessageError::Invalid`] if it does not.
    fn check(&self) -> Result<(), MessageError> {
        Ok(())
    }
}

impl Message for () {
    fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Ok(Vec::new())
    }

    fn decode(_bytes: &[u8]) -> Result<Self, MessageError> {
        Ok(())
    }
}

impl Message for String {
    fn encode(&self) -> Result<Vec<u8>, MessageError> {
        Ok(self.clone().into_bytes())
    }

    fn decode(bytes: &[u8]) -> Result<Self, MessageError> {
        let text = str::from_utf8(bytes);
        text.map(str::to_owned)
            .map_err(|_| MessageError::Unreadable)
    }
}

impl<T: Message> Message for Option<T> {
    fn check(&self) -> Result<(), MessageError> {
        self.iter().try_for_each(T::check)
    }
}

impl<T: Message> Message for Vec<T> {
    fn check(&self) -> Result<(), MessageError> {
        self.iter().try_for_each(T::check)
    }
}

macro_rules! plain {
    ($($plain:ty),*) => { $(impl Message for $plain {})* };
}

plain!(
    bool, char, f32, f64, i8, i16, i32, i64, u8, u16, u32, u64, usize, PathBuf
);

/// Why something can't be sent to another module, or why what came from there can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MessageError {
    /// Its type can't be encoded.
    #[error("the data can't be written")]
    Unwritable,
    /// It is not what was expected.
    #[error("the data can't be read")]
    Unreadable,
    /// It can be read, but does not make sense.
    #[error("{0}")]
    Invalid(&'static str),
}

#[cfg(test)]
#[path = "message_tests.rs"]
mod message_tests;
