use std::marker::PhantomData;
use std::thread;

use crate::{Host, ServiceError};

/// The right to answer one request of another module, now or later. See
/// [`UiModule::request`](crate::UiModule::request).
///
/// If it is dropped, the caller gets an error. It can't leave the shell's UI thread:
///
/// ```compile_fail
/// fn send<T: Send>() {}
/// send::<modshell_sdk::Reply>();
/// ```
#[derive(Debug)]
#[must_use = "the caller gets an error if this is dropped"]
pub struct Reply {
    host: Host,
    id: u64,
    is_sent: bool,
    /// Only the UI thread can answer. On another one, the caller would wait forever.
    not_send: PhantomData<*const ()>,
}

impl Reply {
    pub(crate) fn new(host: Host, id: u64) -> Self {
        Self {
            host,
            id,
            is_sent: false,
            not_send: PhantomData,
        }
    }

    /// Answers the request. The caller gets it after the frame, unless it has failed meanwhile.
    pub fn send(mut self, answer: Result<Vec<u8>, ServiceError>) {
        self.finish(answer);
    }

    fn finish(&mut self, answer: Result<Vec<u8>, ServiceError>) {
        self.is_sent = true;
        // Fails only if nobody waits for it any more.
        let _ = self.host.answer(self.id, answer);
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        // After a panic, the shell tells the caller that the module has failed.
        if !self.is_sent && !thread::panicking() {
            self.finish(Err(ServiceError::new("the service gave no answer")));
        }
    }
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod reply_tests;
