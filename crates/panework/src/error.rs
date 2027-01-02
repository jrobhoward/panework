use pw_service::MessageError;
use thiserror::Error;

/// Why a call through [`Host`](crate::Host) did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CallError {
    /// There is no such command, service or panel, or the service is not in the module's `requires`.
    #[error("not found")]
    NotFound,
    /// The other module is already running, further up the call stack.
    #[error("busy")]
    Busy,
    /// The other module could not be loaded, has failed, or refused the request.
    #[error("the other module failed")]
    ProviderFailed,
    /// Something went wrong in the shell.
    #[error("internal error in the shell")]
    Internal,
    /// The command needs a kind of item that is not selected.
    #[error("nothing suitable is selected")]
    NotSelected,
    /// The request could not be encoded, or the answer could not be read.
    #[error(transparent)]
    Message(#[from] MessageError),
    /// The shell runs on a system or renderer that can't do this.
    #[error("not available on this system or renderer")]
    Unavailable,
}

/// Why a service refused a request.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct ServiceError(String);

impl ServiceError {
    /// An error with this reason.
    pub fn new(reason: impl ToString) -> Self {
        Self(reason.to_string())
    }
}

/// Why the changes in a panel could not be saved.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct SaveError(String);

impl SaveError {
    /// An error with this reason, which is shown to the user.
    pub fn new(reason: impl ToString) -> Self {
        Self(reason.to_string())
    }
}

/// Why a module has not opened a file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct OpenError(String);

impl OpenError {
    /// An error with this reason, which is shown to the user.
    pub fn new(reason: impl ToString) -> Self {
        Self(reason.to_string())
    }
}

/// Why a module can't use a saved state.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct StateError(String);

impl StateError {
    /// An error with this reason, which is shown to the user.
    pub fn new(reason: impl ToString) -> Self {
        Self(reason.to_string())
    }
}
