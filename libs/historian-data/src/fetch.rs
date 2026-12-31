use std::fmt::Debug;

use crate::ValuesRequest;

/// Keeps values up to date while the user changes what should be shown.
///
/// There is one request at a time. If something else is wanted when the answer arrives, that is asked for next, and
/// everything in between is skipped. So a slow source gets no more requests than it can answer.
///
/// `Id` is what identifies a request, such as `RequestId` of the SDK.
#[derive(Debug, Clone)]
pub struct Fetch<Id> {
    asked: Option<(Id, ValuesRequest)>,
    answered: Option<ValuesRequest>,
}

impl<Id> Default for Fetch<Id> {
    fn default() -> Self {
        Self {
            asked: None,
            answered: None,
        }
    }
}

impl<Id: PartialEq> Fetch<Id> {
    /// Whether to ask for these values now. If so, call [`Fetch::asked`] next.
    #[must_use]
    pub fn needs(&self, wanted: &ValuesRequest) -> bool {
        self.asked.is_none() && self.answered.as_ref() != Some(wanted)
    }

    /// Notes that this was asked for.
    pub fn asked(&mut self, id: Id, request: ValuesRequest) {
        self.asked = Some((id, request));
    }

    /// Notes that this could not be asked for. It counts as answered, or else a panel would ask again in each frame.
    pub fn failed(&mut self, request: ValuesRequest) {
        self.asked = None;
        self.answered = Some(request);
    }

    /// Notes an answer, or an error, and returns what was asked for. `None` if it is not the answer to the last request.
    pub fn answered(&mut self, id: &Id) -> Option<&ValuesRequest> {
        let (_, request) = self.asked.take_if(|(asked, _)| asked == id)?;
        Some(self.answered.insert(request))
    }

    /// Whether an answer is on its way.
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// Asks again for everything, since the source has changed or the user wants to try again.
    pub fn restart(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod fetch_tests;
