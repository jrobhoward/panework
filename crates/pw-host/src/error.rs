use std::path::PathBuf;

use thiserror::Error;

/// Why a module could not be loaded or used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum HostError {
    /// The library or bundle could not be opened or started.
    #[error("could not load the module {path}: {reason}", path = .path.display())]
    Load {
        /// The library or bundle.
        path: PathBuf,
        /// What went wrong.
        reason: String,
    },
    /// A text that comes with a module could not be read.
    #[error("could not read {file} of the module {module}: {reason}")]
    Document {
        /// ID of the module.
        module: String,
        /// Name of the file, as in the manifest.
        file: String,
        /// What went wrong.
        reason: String,
    },
    /// No usable module has a panel with this ID.
    #[error("there is no panel {0}")]
    UnknownPanel(String),
    /// No usable module has a command with this ID.
    #[error("there is no command {0}")]
    UnknownCommand(String),
    /// The command needs a kind of item that is not selected.
    #[error("the command {command} needs a selected {kind}")]
    NotSelected {
        /// ID of the command.
        command: String,
        /// The kind of item, as in the manifest.
        kind: String,
    },
    /// No usable module opens files of this kind.
    #[error("there is no module for files of this kind")]
    NoModuleForFile,
    /// A module has not opened a file.
    #[error("{reason}")]
    NotOpened {
        /// The reason of the module, or what is wrong with the path.
        reason: String,
    },
    /// The module is already running further up the call stack, so it can't be called again.
    #[error("the module {0} is busy")]
    Busy(String),
    /// The module failed while handling a message, or had failed before.
    #[error("the module {module} failed: {reason}")]
    Call {
        /// Name of the module.
        module: String,
        /// What went wrong.
        reason: String,
    },
}
