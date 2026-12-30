use semver::{Version, VersionReq};
use thiserror::Error;

/// Why a `module.json` can't be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ManifestError {
    /// Not JSON, or a field is missing or has the wrong type.
    #[error("module.json can't be read: {0}")]
    Syntax(String),
    /// Written for another version of the format.
    #[error("module.json has manifest_version {0}, but only version 1 is supported")]
    UnsupportedVersion(u32),
    /// A value is not allowed.
    #[error("module.json is not valid: {0}")]
    Invalid(String),
}

/// Why a module can't be used together with the others.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Rejection {
    /// An earlier module has the same ID, or contributes something with the same ID.
    #[error("the {kind} {id} already belongs to the module {owner}")]
    Duplicate {
        /// What has the ID, such as "panel".
        kind: &'static str,
        /// The ID.
        id: String,
        /// The module that keeps it.
        owner: String,
    },
    /// Neither the shell nor a usable module provides a service that it needs.
    #[error(
        "it needs the service {service}, which neither this shell nor a usable module provides"
    )]
    MissingService {
        /// Name of the service.
        service: String,
    },
    /// A service that it needs has another version.
    #[error("it needs the service {service} in version {required}, but {provider} has {found}")]
    WrongServiceVersion {
        /// Name of the service.
        service: String,
        /// The versions that would do.
        required: VersionReq,
        /// The version there is.
        found: Version,
        /// Who provides it: the ID of a module, or "the shell".
        provider: String,
    },
    /// It needs a service that in the end needs one of its own.
    #[error("it depends on itself: {}", .path.join(" needs "))]
    Cycle {
        /// Module IDs, starting and ending with the rejected module.
        path: Vec<String>,
    },
}
