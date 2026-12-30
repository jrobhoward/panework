use serde::{Deserialize, Serialize};

use crate::AbiError;

/// Encodes a message.
///
/// # Errors
///
/// Returns [`AbiError::Encode`] if the type cannot be represented. The types in this crate always can.
pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, AbiError> {
    postcard::to_stdvec(message).map_err(|_| AbiError::Encode)
}

/// Decodes a message that must fill `bytes` exactly.
///
/// # Errors
///
/// Returns [`AbiError::Malformed`] if the bytes are not a `T`, and [`AbiError::TrailingBytes`] if
/// something follows it.
pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, AbiError> {
    let (message, rest) = postcard::take_from_bytes(bytes).map_err(|_| AbiError::Malformed)?;
    if rest.is_empty() {
        Ok(message)
    } else {
        Err(AbiError::TrailingBytes(rest.len()))
    }
}
