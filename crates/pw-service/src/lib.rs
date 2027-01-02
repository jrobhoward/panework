//! Describes the services of panework modules.
//!
//! The module that provides a service and those that use it are built at different times, and only bytes pass between
//! them. Here is what turns types into these bytes and back. The SDK, `panework`, passes it on to modules.
//!
//! This crate does not know egui or the shell. So a crate that several modules share can use it, also if they are built
//! with different egui versions.
#![forbid(unsafe_code)]

mod message;

pub use message::{Message, MessageError};
