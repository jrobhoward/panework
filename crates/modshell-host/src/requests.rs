use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use modshell_abi::message::{Answer, AnswerResult, Request, ServiceRequest};

/// Most requests of one module that wait for an answer. More are a mistake, such as one in every frame.
const MAX_WAITING: usize = 1000;

/// Requests to services that can answer later. Modules are meant by their index.
///
/// Both directions wait here until a frame is over, so that no module is called while it is running.
#[derive(Debug, Default)]
pub(crate) struct Requests {
    last_id: Cell<u64>,
    /// Requests without an answer, by ID.
    waiting: RefCell<BTreeMap<u64, Waiting>>,
    /// Requests that their providers don't know yet.
    new: RefCell<Vec<NewRequest>>,
    /// Answers that the callers don't have yet, with the caller.
    answers: RefCell<Vec<(usize, Answer)>>,
}

#[derive(Debug)]
struct Waiting {
    caller: usize,
    provider: Provider,
}

/// Who provides a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Provider {
    Shell,
    Module(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NewRequest {
    pub(crate) caller: usize,
    pub(crate) provider: Provider,
    pub(crate) request: Request,
}

impl Requests {
    /// Returns the ID of the request, or `None` if the caller has too many already.
    pub(crate) fn add(
        &self,
        caller: usize,
        provider: Provider,
        call: ServiceRequest,
    ) -> Option<u64> {
        let mut waiting = self.waiting.borrow_mut();
        let own = waiting.values().filter(|other| other.caller == caller);
        if own.count() >= MAX_WAITING {
            return None;
        }
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        waiting.insert(id, Waiting { caller, provider });
        self.new.borrow_mut().push(NewRequest {
            caller,
            provider,
            request: Request { id, call },
        });
        Some(id)
    }

    /// The requests that are new since the last time.
    pub(crate) fn take_new(&self) -> Vec<NewRequest> {
        let mut new = self.new.take();
        // The caller can have failed meanwhile.
        let waiting = self.waiting.borrow();
        new.retain(|new| waiting.contains_key(&new.request.id));
        new
    }

    /// Takes an answer from a module. Returns whether it was asked for that.
    pub(crate) fn answer(&self, provider: usize, answer: Answer) -> bool {
        let waiting = self.waiting.borrow();
        let is_own = waiting.get(&answer.id);
        let is_own = is_own.is_some_and(|waiting| waiting.provider == Provider::Module(provider));
        drop(waiting);
        if is_own {
            self.finish(answer);
        }
        is_own
    }

    /// Takes an answer from whoever was asked.
    pub(crate) fn finish(&self, answer: Answer) {
        let waiting = self.waiting.borrow_mut().remove(&answer.id);
        if let Some(Waiting { caller, .. }) = waiting {
            self.answers.borrow_mut().push((caller, answer));
        }
    }

    /// Answers a request with an error.
    pub(crate) fn fail(&self, id: u64, reason: String) {
        self.finish(Answer {
            id,
            result: AnswerResult::Failed(reason),
        });
    }

    /// Forgets what a failed module has asked for, and answers what it was asked for with an error.
    pub(crate) fn module_failed(&self, module: usize, reason: &str) {
        let mut waiting = self.waiting.borrow_mut();
        waiting.retain(|_, request| request.caller != module);
        let is_asked = |waiting: &Waiting| waiting.provider == Provider::Module(module);
        let asked = waiting.iter().filter(|(_, waiting)| is_asked(waiting));
        let asked: Vec<u64> = asked.map(|(id, _)| *id).collect();
        drop(waiting);
        for id in asked {
            self.fail(id, reason.to_owned());
        }
    }

    /// The answers that came since the last time, with the modules that wait for them.
    pub(crate) fn take_answers(&self) -> Vec<(usize, Answer)> {
        self.answers.take()
    }
}

#[cfg(test)]
#[path = "requests_tests.rs"]
mod requests_tests;
