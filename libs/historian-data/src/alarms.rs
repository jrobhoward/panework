use serde::{Deserialize, Serialize};

use crate::{Message, MessageError, Time};

/// The answer to [`ALARMS`](crate::ALARMS).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlarmList {
    /// All alarms, also those that are normal, sorted by name.
    pub alarms: Vec<Alarm>,
}

/// Something that somebody should look at when it happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    /// Its unique name, such as `pump-1-pressure`.
    pub name: String,
    /// How it is now.
    pub state: AlarmState,
    /// What was measured when the state changed, or another text about it. Can be empty.
    pub value: String,
    /// When the state changed last. `None` if it never did.
    pub changed: Option<Time>,
}

/// The states of an alarm. The most urgent ones come first.
#[allow(
    clippy::exhaustive_enums,
    reason = "a new one would be a new version of the service"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AlarmState {
    /// It has happened, and nobody has acknowledged it.
    Active,
    /// It is over, but nobody has acknowledged it.
    Cleared,
    /// It has happened, and somebody knows.
    Acknowledged,
    /// Nothing has happened.
    Normal,
}

impl AlarmState {
    /// Whether somebody should acknowledge it.
    #[must_use]
    pub fn is_new(self) -> bool {
        matches!(self, Self::Active | Self::Cleared)
    }
}

impl Message for AlarmList {
    fn check(&self) -> Result<(), MessageError> {
        if self.alarms.is_sorted_by(|a, b| a.name < b.name) {
            Ok(())
        } else {
            Err(MessageError::Invalid("the alarms are not sorted by name"))
        }
    }
}

#[cfg(test)]
#[path = "alarms_tests.rs"]
mod alarms_tests;
