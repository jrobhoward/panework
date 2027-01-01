//! The tables of the data historian in Postgres, and how to read them.
//!
//! [`SCHEMA`] creates the tables, in the Postgres schema `historian`:
//!
//! | Table | What it holds |
//! |---|---|
//! | `tag` | The measured quantities, with name, unit and description |
//! | `value` | One row for each value of a tag, with its time. NULL says that nothing could be measured |
//! | `value_minute` | The lowest and the highest value of each minute. Triggers write it, nobody else has to |
//!
//! [`Reader`] answers the same questions as the service of `historian-data`. It can change the unit and the description
//! of a tag, and writes nothing else. Whoever has measured something adds rows to `tag` and `value`.
//!
//! Everything here needs a Tokio runtime with time and network.
#![forbid(unsafe_code)]

mod encryption;
mod reader;
mod settings;
mod time;

use std::error::Error as _;
use std::io;

use thiserror::Error;
use tokio_postgres::error::SqlState;

pub use crate::reader::Reader;
pub use crate::settings::Settings;

/// The commands that create the tables in an empty database.
pub const SCHEMA: &str = include_str!("schema.sql");

/// Why something can't be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ReadError {
    /// The settings can't be right.
    #[error("{0}")]
    Settings(&'static str),
    /// The certificates that should prove who the server is can't be read.
    #[error("the certificates can't be used: {0}")]
    Certificates(String),
    /// The server does not accept this user or password.
    #[error("the database does not let this user in: {0}")]
    Login(String),
    /// The server is there, but the tables are not.
    #[error("the database has no tables of the historian")]
    NoTables,
    /// There is no connection, or no longer.
    #[error("no connection to the database: {0}")]
    Connection(String),
    /// The server took too long. The connection can't be used any more.
    #[error("the database has not answered in time")]
    TooSlow,
    /// The server has refused a request.
    #[error("the database reports an error: {0}")]
    Refused(String),
}

impl ReadError {
    /// Whether trying again later can help, without other settings.
    #[must_use]
    pub fn can_pass(&self) -> bool {
        !matches!(
            self,
            Self::Settings(_) | Self::Certificates(_) | Self::Login(_)
        )
    }

    /// Whether the connection can still be used.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Refused(_))
    }
}

impl From<tokio_postgres::Error> for ReadError {
    fn from(error: tokio_postgres::Error) -> Self {
        let Some(reported) = error.as_db_error() else {
            return match error.source() {
                // The server wants a password and there is none, or it can't prove that it knows the password.
                Some(cause) if !cause.is::<io::Error>() => Self::Login(cause.to_string()),
                // What the error says itself is as short as "error connecting to server".
                Some(cause) => Self::Connection(cause.to_string()),
                None => Self::Connection(error.to_string()),
            };
        };
        let message = reported.message().to_owned();
        let code = reported.code();
        if *code == SqlState::UNDEFINED_TABLE || *code == SqlState::INVALID_SCHEMA_NAME {
            Self::NoTables
        } else if code.code().starts_with("28") {
            Self::Login(message)
        } else if code.code().starts_with("57P") {
            // The server is stopping or starting.
            Self::Connection(message)
        } else {
            Self::Refused(message)
        }
    }
}
