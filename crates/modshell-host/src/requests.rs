use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use modshell_abi::message::{Answer, AnswerResult, Request};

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
    /// Requests to modules that don't know them yet, with the provider.
    new: RefCell<Vec<(usize, Request)>>,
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

impl Requests {
    /// Notes that a module waits for an answer. Returns the ID of the request, or `None` if the module has too many
    /// already.
    pub(crate) fn add(&self, caller: usize, provider: Provider) -> Option<u64> {
        let mut waiting = self.waiting.borrow_mut();
        let own = waiting.values().filter(|other| other.caller == caller);
        if own.count() >= MAX_WAITING {
            return None;
        }
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        waiting.insert(id, Waiting { caller, provider });
        Some(id)
    }

    /// Keeps a request for the module that has to answer it.
    pub(crate) fn pass_on(&self, provider: usize, request: Request) {
        self.new.borrow_mut().push((provider, request));
    }

    /// The requests that are new since the last time, with their providers.
    pub(crate) fn take_new(&self) -> Vec<(usize, Request)> {
        let mut new = self.new.take();
        // The caller can have failed meanwhile.
        let waiting = self.waiting.borrow();
        new.retain(|(_, request)| waiting.contains_key(&request.id));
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
