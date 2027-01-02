use std::fmt;
use std::marker::PhantomData;

/// A method of a service, with the types of its request `Q` and its answer `A`.
///
/// The module that provides the service and those that call it use the same value. So they can't disagree about the types.
pub struct Method<Q, A> {
    service: &'static str,
    name: &'static str,
    types: PhantomData<fn(Q) -> A>,
}

impl<Q, A> Method<Q, A> {
    /// The method `name` of this service.
    #[must_use]
    pub const fn new(service: &'static str, name: &'static str) -> Self {
        Self {
            service,
            name,
            types: PhantomData,
        }
    }

    /// Name of the service, as in the manifests.
    #[must_use]
    pub const fn service(self) -> &'static str {
        self.service
    }

    /// Name of the method.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }
}

// Derived, these would ask for the same of both types.
impl<Q, A> Clone for Method<Q, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Q, A> Copy for Method<Q, A> {}

impl<Q, A> fmt::Debug for Method<Q, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.service, self.name)
    }
}

#[cfg(test)]
#[path = "method_tests.rs"]
mod method_tests;
