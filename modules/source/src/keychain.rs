//! Passwords in the keychain of the system: Keychain on macOS, Credential Manager on Windows, and on Linux whatever
//! provides the Secret Service, such as KWallet or GNOME Keyring.
//!
//! The system may ask the user to unlock it, so these calls can take long.

use historian_postgres::Settings;
use keyring::v1::{Entry, Error};

/// Where passwords are kept. Tests have one of their own.
pub(crate) trait Keychain: Send + Sync {
    /// The password for this database, if there is one.
    fn read(&self, settings: &Settings) -> Result<Option<String>, String>;

    /// Keeps a password, instead of the one from before.
    fn write(&self, settings: &Settings, password: &str) -> Result<(), String>;
}

/// The one of the system.
pub(crate) struct SystemKeychain;

impl Keychain for SystemKeychain {
    fn read(&self, settings: &Settings) -> Result<Option<String>, String> {
        match entry(settings)?.get_password() {
            Ok(password) => Ok(Some(password)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn write(&self, settings: &Settings, password: &str) -> Result<(), String> {
        let written = entry(settings)?.set_password(password);
        written.map_err(|error| error.to_string())
    }
}

fn entry(settings: &Settings) -> Result<Entry, String> {
    // Where there is no keychain, this says more than the error of `new`.
    let status = Entry::store_status().as_ref();
    status.map_err(ToString::to_string)?;
    Entry::new("panework historian", &account(settings)).map_err(|error| error.to_string())
}

/// What the password is for. It is not sent to another server or user than the one that it was entered for.
fn account(settings: &Settings) -> String {
    let Settings {
        host,
        port,
        database,
        user,
        ..
    } = settings;
    format!("{user}@{host}:{port}/{database}")
}

#[cfg(test)]
#[path = "keychain_tests.rs"]
pub(crate) mod keychain_tests;
