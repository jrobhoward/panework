use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

/// Something that modules send each other: a request, an answer, or the data of a selected item.
///
/// It is encoded with `postcard`, which does not describe itself: adding, removing or reordering a field or an enum
/// variant changes the format. So a change of such a type needs a new major version of the service.
pub trait Message: Serialize + DeserializeOwned {
    /// Encodes it. The result is empty in the case, not known to happen, that this fails.
    #[must_use]
    fn encode(&self) -> Vec<u8> {
        postcard::to_stdvec(self).unwrap_or_default()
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
    /// have mistakes, so whoever reads it should not have to think of that.
    ///
    /// # Errors
    ///
    /// Returns [`MessageError::Invalid`] if it does not.
    fn check(&self) -> Result<(), MessageError>;
}

/// Why something from another module can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MessageError {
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
