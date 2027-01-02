//! Describes the services of panework modules.
//!
//! The module that provides a service and those that use it are built at different times, and only bytes pass between
//! them. Here is what turns types into these bytes and back. The SDK, `panework`, passes it on to modules.
//!
//! This crate does not know egui or the shell. So a crate that several modules share can use it, also if they are built
//! with different egui versions. Such a crate has the name of the service, its methods and their types:
//!
//! ```
//! use pw_service::{Message, Method};
//! use serde::{Deserialize, Serialize};
//!
//! /// Name of the service.
//! pub const SERVICE: &str = "weather.station";
//! /// Method that returns what was measured at a place.
//! pub const MEASURE: Method<String, Weather> = Method::new(SERVICE, "measure");
//!
//! #[derive(Debug, Serialize, Deserialize)]
//! pub struct Weather {
//!     pub temperature: f32,
//!     pub is_raining: bool,
//! }
//!
//! impl Message for Weather {}
//! ```
#![forbid(unsafe_code)]

mod encoded;
mod message;
mod method;

pub use encoded::Encoded;
pub use message::{Message, MessageError};
pub use method::Method;
