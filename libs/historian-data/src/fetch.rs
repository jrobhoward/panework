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

impl<Id> Fetch<Id> {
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

    /// Notes an answer, and returns it with what was asked for. `answer` gets the ID of the last request, and returns
    /// `None` if it has the answer to another one. An error is an answer too.
    pub fn answered<A>(
        &mut self,
        answer: impl FnOnce(&Id) -> Option<A>,
    ) -> Option<(&ValuesRequest, A)> {
        let answer = answer(&self.asked.as_ref()?.0)?;
        let (_, request) = self.asked.take()?;
        Some((self.answered.insert(request), answer))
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
