use std::fmt;
use std::marker::PhantomData;
use std::thread;

use pw_service::{Encoded, Message};

use crate::ServiceError;

/// What the caller gets if the module gives up a request without a word.
pub(crate) const NO_ANSWER: &str = "the service gave no answer";

/// The right to answer one request of another module, now or later. `A` is the type of the answer. See
/// [`Request::later`](crate::Request::later).
///
/// If it is dropped, the caller gets an error. It can't leave the shell's UI thread:
///
/// ```compile_fail
/// fn send<T: Send>() {}
/// send::<panework::Reply<String>>();
/// ```
#[must_use = "the caller gets an error if this is dropped"]
pub struct Reply<A> {
    ticket: Ticket,
    answer: PhantomData<fn(A)>,
}

impl<A> Reply<A> {
    pub(crate) fn new(ticket: Ticket) -> Self {
        Self {
            ticket,
            answer: PhantomData,
        }
    }

    /// Answers the request. The caller gets it after the frame, unless it has failed meanwhile.
    pub fn send(self, answer: Result<A, ServiceError>)
    where
        A: Message,
    {
        self.ticket.send(encode(answer));
    }

    /// Like [`Reply::send`], for an answer that is encoded already, for example by another thread.
    pub fn send_encoded(self, answer: Result<Encoded<A>, ServiceError>) {
        self.ticket.send(answer.map(Encoded::into_bytes));
    }
}

impl<A> fmt::Debug for Reply<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reply").finish_non_exhaustive()
    }
}

pub(crate) fn encode<A: Message>(answer: Result<A, ServiceError>) -> Result<Vec<u8>, ServiceError> {
    answer?.encode().map_err(ServiceError::new)
}

type Send = Box<dyn FnOnce(Result<Vec<u8>, ServiceError>)>;

/// The right to answer a request, for which the type of the answer does not matter.
pub(crate) struct Ticket {
    /// Takes the answer. `None` once there is one.
    send: Option<Send>,
}

impl Ticket {
    pub(crate) fn new(send: impl FnOnce(Result<Vec<u8>, ServiceError>) + 'static) -> Self {
        Self {
            send: Some(Box::new(send)),
        }
    }

    pub(crate) fn send(mut self, answer: Result<Vec<u8>, ServiceError>) {
        if let Some(send) = self.send.take() {
            send(answer);
        }
    }
}

impl fmt::Debug for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ticket").finish_non_exhaustive()
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        // After a panic, the shell tells the caller that the module has failed.
        if let Some(send) = self.send.take()
            && !thread::panicking()
        {
            send(Err(ServiceError::new(NO_ANSWER)));
        }
    }
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod reply_tests;
