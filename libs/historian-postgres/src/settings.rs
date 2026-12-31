use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio_postgres::Config;

use crate::ReadError;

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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: "localhost".to_owned(),
            port: 5432,
            database: "historian".to_owned(),
            user: String::new(),
        }
    }
}

impl Settings {
    /// Whether the server is on this computer.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.host.starts_with('/') || ["localhost", "127.0.0.1", "::1"].contains(&&*self.host)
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
