use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::sync::Arc;

use pw_service::{Encoded, Message};

use crate::ServiceError;

/// Tells the requests of a module apart. `A` is the type of the answer. See
/// [`Host::request_service`](crate::Host::request_service).
pub struct RequestId<A> {
    pub(crate) number: u64,
    answer: PhantomData<fn() -> A>,
}

impl<A> RequestId<A> {
    pub(crate) fn new(number: u64) -> Self {
        Self {
            number,
            answer: PhantomData,
        }
    }
}

// Derived, these would ask for the same of the answer.
impl<A> Clone for RequestId<A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A> Copy for RequestId<A> {}

impl<A> PartialEq for RequestId<A> {
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

impl<A> Eq for RequestId<A> {}

impl<A> Hash for RequestId<A> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.number.hash(state);
    }
}

impl<A> fmt::Debug for RequestId<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RequestId({})", self.number)
    }
}

/// The answer to one of the requests that the module has made. [`UiModule::answered`](crate::UiModule::answered) gets it.
///
/// Only the ID of the request opens it, and says what it is:
///
/// ```
/// # use panework::{Answer, RequestId, egui};
/// struct Notes {
///     asked: Option<RequestId<Vec<String>>>,
///     titles: Vec<String>,
///     problem: String,
/// }
///
/// impl Notes {
///     fn answered(&mut self, answer: &Answer) {
///         if let Some(titles) = self.asked.and_then(|asked| answer.to(asked)) {
///             match titles {
///                 Ok(titles) => self.titles = titles,
///                 Err(error) => self.problem = error.to_string(),
///             }
///         }
///     }
/// }
/// ```
#[derive(Debug)]
pub struct Answer {
    number: u64,
    /// Nobody knows the type before the ID of the request is there.
    result: Result<Arc<Vec<u8>>, ServiceError>,
}

impl Answer {
    pub(crate) fn new(number: u64, result: Result<Vec<u8>, ServiceError>) -> Self {
        let result = result.map(Arc::new);
        Self { number, result }
    }

    /// The answer, or `None` if it belongs to another request.
    ///
    /// It is an error if the service refused the request, if its module failed, or if the answer can't be read. The
    /// reason is for the user.
    pub fn to<A: Message>(&self, request: RequestId<A>) -> Option<Result<A, ServiceError>> {
        let answer = self.encoded_to(request)?;
        Some(answer.and_then(|answer| answer.decode().map_err(ServiceError::new)))
    }

    /// Like [`Answer::to`], but the answer is not read yet. That is for large ones, which another thread can read.
    pub fn encoded_to<A>(&self, request: RequestId<A>) -> Option<Result<Encoded<A>, ServiceError>> {
        (request.number == self.number).then(|| {
            let answer = self.result.clone();
            answer.map(Encoded::from_bytes)
        })
    }
}

#[cfg(test)]
#[path = "answer_tests.rs"]
mod answer_tests;
