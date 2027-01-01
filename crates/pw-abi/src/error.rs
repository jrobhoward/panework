use thiserror::Error;

/// Why a message or a host function table was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum AbiError {
    /// The value could not be encoded.
    #[error("the message could not be encoded")]
    Encode,
    /// The bytes are not a valid message of the expected type.
    #[error("the message is malformed or truncated")]
    Malformed,
    /// A valid message was followed by more bytes.
    #[error("the message has {0} unexpected bytes at the end")]
    TrailingBytes(usize),
    /// The host function table is smaller than this version needs, or was cut short.
    #[error("the host function table has {actual} bytes, but {expected} are needed")]
    HostApiSize {
        /// Bytes needed.
        expected: usize,
        /// Bytes available.
        actual: usize,
    },
    /// The host uses another version of the contract.
    #[error("the host uses ABI version {actual}, but {expected} is needed")]
    AbiVersion {
        /// The version this crate implements.
        expected: u32,
        /// The version the host reported.
        actual: u32,
    },
}
