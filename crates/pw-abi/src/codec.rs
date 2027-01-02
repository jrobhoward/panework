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

/// Decodes a message that must fill `bytes` exactly. This is for the shell, and for the formats of services.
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

/// Decodes a message from the shell, which can be longer than a `T`. A newer shell may have added fields at its end, and
/// those are left out.
///
/// # Errors
///
/// Returns [`AbiError::Malformed`] if the bytes don't begin with a `T`.
pub fn decode_known<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, AbiError> {
    postcard::from_bytes(bytes).map_err(|_| AbiError::Malformed)
}
