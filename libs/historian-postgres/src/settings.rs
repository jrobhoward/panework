use std::path::Path;
use std::time::Duration;

use rustls::ClientConfig;
use serde::{Deserialize, Serialize};
use tokio_postgres::Config;

use crate::ReadError;
use crate::encryption::client_config;

/// Where the database is. The password is not part of it, since these are saved as they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Settings {
    /// Name or address of the server. On Linux and macOS, it can also be the directory of the server's socket, such as
    /// `/var/run/postgresql`.
    pub host: String,
    /// Port of the server.
    pub port: u16,
    /// Name of the database.
    pub database: String,
    /// Name of the user in the database. If it is empty, that of the user of this computer.
    pub user: String,
    /// Whether the connection is encrypted. If so, there is none unless the server has a valid certificate for its name.
    /// Without effect for the directory of a socket, since nobody else can listen there.
    pub encrypted: bool,
    /// A PEM file with the certificates that are trusted, instead of those that the system trusts. Can be empty.
    pub certificates: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: "localhost".to_owned(),
            port: 5432,
            database: "historian".to_owned(),
            user: String::new(),
            encrypted: false,
            certificates: String::new(),
        }
    }
}

impl Settings {
    /// Whether the server is reached by way of a socket in the file system.
    #[must_use]
    pub fn is_socket(&self) -> bool {
        self.host.starts_with('/')
    }

    /// Whether the server is on this computer.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.is_socket() || ["localhost", "127.0.0.1", "::1"].contains(&&*self.host)
    }

    /// `None` if the connection should not be encrypted.
    pub(crate) fn encryption(&self) -> Result<Option<ClientConfig>, ReadError> {
        if !self.encrypted || self.is_socket() {
            return Ok(None);
        }
        let file = Some(Path::new(&self.certificates));
        let file = file.filter(|file| !file.as_os_str().is_empty());
        client_config(file).map(Some)
    }

    pub(crate) fn config(&self, password: Option<&str>) -> Result<Config, ReadError> {
        for (value, problem) in [
            (&self.host, "the name of the server is missing"),
            (&self.database, "the name of the database is missing"),
        ] {
            if value.is_empty() {
                return Err(ReadError::Settings(problem));
            }
        }
        let texts = [&self.host, &self.database, &self.user];
        if texts.into_iter().any(|text| text.contains('\0')) {
            return Err(ReadError::Settings(
                "the settings have a character that is not possible",
            ));
        }
        let mut config = Config::new();
        config
            .host(&self.host)
            .port(self.port)
            .dbname(&self.database)
            .application_name("historian")
            // So that a server that has vanished is noticed, also if nobody asks it anything.
            .keepalives_idle(Duration::from_secs(20))
            .keepalives_interval(Duration::from_secs(5))
            .keepalives_retries(3);
        if !self.user.is_empty() {
            config.user(&self.user);
        }
        if let Some(password) = password {
            config.password(password);
        }
        Ok(config)
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
