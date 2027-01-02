//! Notices when other programs change files.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;

use crate::file::Stamp;

/// How often the files are looked at. Asking the system to tell of changes would need another crate, and does not work on
/// all network drives.
const PERIOD: Duration = Duration::from_secs(1);

/// The files that are open, with how they were when they were read or written.
pub(crate) type Files = Vec<(PathBuf, Option<Stamp>)>;

/// Looks at files on a thread, which ends when this is dropped.
#[derive(Debug)]
pub(crate) struct Watch {
    files: Arc<Mutex<Files>>,
    /// Nothing is ever sent.
    _stop: Sender<()>,
}

impl Watch {
    /// Calls `wake` on the thread once for each change.
    pub(crate) fn new(wake: impl Fn() + Send + 'static) -> Self {
        Self::with_period(PERIOD, wake)
    }

    fn with_period(period: Duration, wake: impl Fn() + Send + 'static) -> Self {
        let files = Arc::new(Mutex::new(Files::new()));
        let (stop, stopped) = mpsc::channel();
        let shared = Arc::clone(&files);
        thread::spawn(move || {
            while stopped.recv_timeout(period) == Err(RecvTimeoutError::Timeout) {
                // Not with the lock: the disk can be slow.
                let known = shared.lock().clone();
                let now: Files = known
                    .iter()
                    .map(|(path, _)| (path.clone(), Stamp::of(path)))
                    .collect();
                if now == known {
                    continue;
                }
                let mut files = shared.lock();
                // Otherwise the module has just said something newer, and the next round looks again.
                if *files == known {
                    *files = now;
                    drop(files);
                    wake();
                }
            }
        });
        Self { files, _stop: stop }
    }

    /// Replaces what was there before.
    pub(crate) fn set_files(&self, files: Files) {
        *self.files.lock() = files;
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod watch_tests;
