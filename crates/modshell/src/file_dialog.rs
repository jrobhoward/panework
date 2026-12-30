use std::fmt;
use std::sync::mpsc::{Receiver, TryRecvError};

use modshell_host::DialogChoice;

#[cfg(target_os = "linux")]
#[path = "file_dialog/portal.rs"]
mod system;
#[cfg(not(target_os = "linux"))]
#[path = "file_dialog/rfd.rs"]
mod system;

pub(crate) use system::open;

/// A dialog of the system in which the user chooses a file.
///
/// Dropping it closes the dialog, but only on Linux. Elsewhere it stays open, and what the user chooses is ignored.
pub(crate) struct FileDialog {
    /// Gets one choice, from the thread that waits for the user.
    choice: Receiver<DialogChoice>,
    close: Option<Box<dyn FnOnce()>>,
}

impl FileDialog {
    pub(crate) fn new(choice: Receiver<DialogChoice>, close: Option<Box<dyn FnOnce()>>) -> Self {
        Self { choice, close }
    }

    /// What the user chose, once.
    pub(crate) fn choice(&self) -> Option<DialogChoice> {
        match self.choice.try_recv() {
            Ok(choice) => Some(choice),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(DialogChoice::NotShown(
                "the shell has lost the system's dialog".to_owned(),
            )),
        }
    }
}

impl fmt::Debug for FileDialog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileDialog").finish_non_exhaustive()
    }
}

impl Drop for FileDialog {
    fn drop(&mut self) {
        if let Some(close) = self.close.take() {
            close();
        }
    }
}
