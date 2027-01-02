use std::cell::RefCell;
use std::rc::Rc;
use std::thread;

use pw_abi::message::ServiceCall;
use pw_service::{Message, Method};

use crate::reply::{NO_ANSWER, Ticket, encode};
use crate::{Reply, ServiceError};

/// What another module wants from a service of this one. [`UiModule::serve`](crate::UiModule::serve) gets it, and names
/// what it can do, one method after the other:
///
/// ```
/// use panework::{Host, Method, Reply, Request, ServiceError, UiModule, egui};
///
/// const ADD: Method<Vec<u32>, u32> = Method::new("example.math", "add");
/// const PRIMES: Method<u32, Vec<u32>> = Method::new("example.math", "primes");
///
/// #[derive(Default)]
/// struct Math {
///     /// What a thread is looking for.
///     waiting: Vec<(u32, Reply<Vec<u32>>)>,
/// }
///
/// impl UiModule for Math {
///     fn ui(&mut self, _panel_id: &str, _ui: &mut egui::Ui, _host: &Host) {}
///
///     fn serve(&mut self, request: Request, _host: &Host) {
///         request
///             .answer(ADD, |numbers| {
///                 let sum = numbers.into_iter().try_fold(0_u32, u32::checked_add);
///                 sum.ok_or_else(|| ServiceError::new("the sum is too large"))
///             })
///             .later(PRIMES, |limit, reply| self.waiting.push((limit, reply)));
///     }
/// }
/// ```
///
/// A request for anything else is refused, and so is one that can't be read. If the same method is named twice, the first
/// one counts.
#[derive(Debug)]
pub struct Request {
    /// `None` once a method has taken it.
    open: Option<(ServiceCall, Caller)>,
}

/// Who wants to know.
#[derive(Debug)]
enum Caller {
    /// It goes on when the module returns, so the answer has to be there by then.
    Waits(Slot),
    Later(Ticket),
}

impl Caller {
    fn send(self, answer: Encoded) {
        match self {
            Self::Waits(slot) => drop(slot.0.replace(Some(answer))),
            Self::Later(ticket) => ticket.send(answer),
        }
    }
}

type Encoded = Result<Vec<u8>, ServiceError>;

/// Where the answer for a caller that waits is put.
#[derive(Debug, Clone, Default)]
pub(crate) struct Slot(Rc<RefCell<Option<Encoded>>>);

impl Slot {
    /// The answer, now that the module has returned.
    pub(crate) fn take(&self) -> Encoded {
        let answer = self.0.take();
        answer.unwrap_or_else(|| Err(ServiceError::new(NO_ANSWER)))
    }
}

impl Request {
    /// A call whose caller waits.
    pub(crate) fn waiting(call: ServiceCall) -> (Self, Slot) {
        let slot = Slot::default();
        let caller = Caller::Waits(slot.clone());
        let open = Some((call, caller));
        (Self { open }, slot)
    }

    /// A request that can be answered later.
    pub(crate) fn patient(call: ServiceCall, ticket: Ticket) -> Self {
        let caller = Caller::Later(ticket);
        Self {
            open: Some((call, caller)),
        }
    }

    /// Name of the service.
    #[must_use]
    pub fn service(&self) -> &str {
        self.open.as_ref().map_or("", |(call, _)| &call.service)
    }

    /// ID of the module that wants it, such as `pw.search`. It is empty once a method has taken the request, like the
    /// name of the service.
    ///
    /// The shell takes the ID from the manifest of the caller. That is enough to tell modules apart, for example in a
    /// log. It is no protection: modules are native code, and anybody can write any ID into a manifest.
    #[must_use]
    pub fn caller(&self) -> &str {
        self.open.as_ref().map_or("", |(call, _)| &call.caller)
    }

    /// Takes the request if it is for this method, and answers it with what `answer` returns. That works for
    /// [`Host::call_service`](crate::Host::call_service) and for
    /// [`Host::request_service`](crate::Host::request_service).
    ///
    /// An error is a reason. After a request, the caller gets it. After a call, the caller
    /// only learns that the call failed, and the shell logs the reason at the debug level.
    pub fn answer<Q: Message, A: Message>(
        mut self,
        method: Method<Q, A>,
        answer: impl FnOnce(Q) -> Result<A, ServiceError>,
    ) -> Self {
        if let Some((request, caller)) = self.take(method) {
            caller.send(encode(request.and_then(answer)));
        }
        self
    }

    /// Takes the request if it is for this method. The answer can come later: keep the [`Reply`] until it is there, for
    /// example while a thread is working on it. When the thread is done, it calls [`Waker::wake`](crate::Waker::wake),
    /// and [`UiModule::woken`](crate::UiModule::woken) is the place to send the answer.
    ///
    /// This is only for requests. With a call, the caller would have to wait, and the
    /// whole shell with it, so that is refused.
    pub fn later<Q: Message, A>(
        mut self,
        method: Method<Q, A>,
        take: impl FnOnce(Q, Reply<A>),
    ) -> Self {
        match self.take(method) {
            None => {}
            Some((Ok(request), Caller::Later(ticket))) => take(request, Reply::new(ticket)),
            Some((Ok(_), caller @ Caller::Waits(_))) => {
                let reason = format!("{method:?} takes time, and can only be requested");
                caller.send(Err(ServiceError::new(reason)));
            }
            Some((Err(error), caller)) => caller.send(Err(error)),
        }
        self
    }

    fn take<Q: Message, A>(
        &mut self,
        method: Method<Q, A>,
    ) -> Option<(Result<Q, ServiceError>, Caller)> {
        let (call, caller) = self.open.take_if(|(call, _)| {
            (call.service.as_str(), call.method.as_str()) == (method.service(), method.name())
        })?;
        let request = Q::decode(&call.payload).map_err(ServiceError::new);
        Some((request, caller))
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // After a panic, the shell tells the caller that the module has failed.
        if let Some((call, caller)) = self.open.take()
            && !thread::panicking()
        {
            let reason = format!("no method {}/{}", call.service, call.method);
            caller.send(Err(ServiceError::new(reason)));
        }
    }
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod request_tests;
