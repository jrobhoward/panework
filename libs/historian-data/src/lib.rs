//! What the modules of the data historian say to each other.
//!
//! One module provides the service [`SERVICE`]. The others ask it for tags and values with
//! `Host::request_service`. Tags and views also travel with the shell's selection and with drags, as the kinds
//! [`TAG`] and [`VIEW`]. [`FOLLOWS`] belongs to a view.
//!
//! A tag is one measured quantity, such as the temperature in a boiler. Its name is a path with `/` between the parts,
//! and is unique.
//!
//! # Methods of the service
//!
//! | Method | Request | Answer |
//! |---|---|---|
//! | [`TAGS`] | empty | [`TagList`] |
//! | [`VALUES`] | [`ValuesRequest`] | [`Values`], with one [`Series`] for each tag of the request |
//!
//! The answers can take a while. An error is a reason for the user. If there are other tags or values than before, the
//! service reports that it has changed.
//!
//! # Alarms
//!
//! The same module can also provide the service [`ALARM_SERVICE`]. It reports that it has changed whenever an alarm has.
//!
//! | Method | Request | Answer |
//! |---|---|---|
//! | [`ALARMS`] | empty | [`AlarmList`] |
//! | [`ACKNOWLEDGE`] | the name of an alarm as UTF-8 | empty, once that is done |
//!
//! Everything is encoded with `postcard`, which does not describe itself. So a change of these types needs a new major
//! version of the service.
#![forbid(unsafe_code)]

mod alarms;
mod fetch;
mod follow;
mod parts;
mod text;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use crate::alarms::{Alarm, AlarmList, AlarmState};
pub use crate::fetch::Fetch;
pub use crate::follow::{Followed, follow};
pub use crate::parts::Parts;
pub use crate::text::number;

/// Name of the service.
pub const SERVICE: &str = "historian.source";
/// Method that returns all tags.
pub const TAGS: &str = "tags";
/// Method that returns values of some tags.
pub const VALUES: &str = "values";

/// Name of the service for alarms.
pub const ALARM_SERVICE: &str = "historian.alarms";
/// Method that returns all alarms.
pub const ALARMS: &str = "alarms";
/// Method that acknowledges an alarm.
pub const ACKNOWLEDGE: &str = "acknowledge";

/// Kind of a selected or dragged tag. Its data is the name as UTF-8.
pub const TAG: &str = "historian.tag";
/// Kind of a selected [`View`].
pub const VIEW: &str = "historian.view";
/// Kind of an item without data, which is selected together with a [`VIEW`] if that moves on with the time. Its time
/// range ends now then, and [`follow`] says how to go on.
pub const FOLLOWS: &str = "historian.follows";

/// Tags in one request, at most.
pub const MAX_TAGS: usize = 100;
/// Points for each tag in one request, at most.
pub const MAX_POINTS: u32 = 50_000;

/// A time in microseconds since the start of 1970 in UTC, as in Postgres. It can be before that.
pub type Time = i64;
/// Microseconds in a second.
pub const SECOND: Time = 1_000_000;

/// The answer to [`TAGS`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagList {
    /// All tags, sorted by name.
    pub tags: Vec<Tag>,
}

/// One measured quantity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    /// Its unique name, such as `Plant/Boiler/Temperature`.
    pub name: String,
    /// The unit of its values, such as `°C`. Can be empty.
    pub unit: String,
    /// What it is, for the user. Can be empty.
    pub description: String,
}

/// The request of [`VALUES`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValuesRequest {
    /// Names of the tags. At most [`MAX_TAGS`].
    pub tags: Vec<String>,
    /// Start of the time range.
    pub from: Time,
    /// End of the time range, which is not part of it.
    pub to: Time,
    /// How many points each tag may have, from 1 to [`MAX_POINTS`]. With more values than that, the time range is
    /// divided into parts of the same length, but not into more than this. Each gets one point with the lowest and the
    /// highest value. [`Parts`] says where they begin.
    pub points: u32,
}

/// The answer to [`VALUES`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Values {
    /// One for each tag of the request, in the same order. `None` stands for a tag that does not exist.
    pub series: Vec<Option<Series>>,
}

/// Values of one tag.
///
/// The last value before the time range and the first one after it are included, if there are any. So a line can reach
/// the edges of a chart. The three lists have the same length.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// The unit of the values. Can be empty.
    pub unit: String,
    /// Whether points stand for several values each. Otherwise the lowest value of each is also the highest.
    pub is_reduced: bool,
    /// When each point starts. Later ones follow earlier ones, and none is there twice.
    pub times: Vec<Time>,
    /// The lowest value of each point. NaN marks a gap, in which nothing was measured.
    pub low: Vec<f64>,
    /// The highest value of each point. NaN in a gap.
    pub high: Vec<f64>,
}

/// What a chart shows. A chart selects this when the user works with it, so that other modules can follow.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    /// What the chart is called.
    pub title: String,
    /// Names of its tags.
    pub tags: Vec<String>,
    /// Start of the time range.
    pub from: Time,
    /// End of the time range, which is not part of it.
    pub to: Time,
}

/// Why something from another module can't be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DataError {
    /// It is not what was expected.
    #[error("the data can't be read")]
    Unreadable,
    /// It can be read, but does not make sense.
    #[error("{0}")]
    Invalid(&'static str),
}

/// Something that modules send each other.
pub trait Message: Serialize + DeserializeOwned {
    /// Encodes it. The result is empty in the case, not known to happen, that this fails.
    #[must_use]
    fn encode(&self) -> Vec<u8> {
        postcard::to_stdvec(self).unwrap_or_default()
    }

    /// Reads what [`Message::encode`] returned.
    ///
    /// # Errors
    ///
    /// Returns [`DataError`] if this is something else, or if it does not keep to what the type promises.
    fn decode(bytes: &[u8]) -> Result<Self, DataError> {
        let (message, rest): (Self, _) =
            postcard::take_from_bytes(bytes).map_err(|_| DataError::Unreadable)?;
        if !rest.is_empty() {
            return Err(DataError::Unreadable);
        }
        message.check()?;
        Ok(message)
    }

    /// Whether it keeps to what the type promises.
    ///
    /// # Errors
    ///
    /// Returns [`DataError::Invalid`] if it does not.
    fn check(&self) -> Result<(), DataError>;
}

impl Message for TagList {
    fn check(&self) -> Result<(), DataError> {
        if self.tags.is_sorted_by(|a, b| a.name < b.name) {
            Ok(())
        } else {
            Err(DataError::Invalid("the tags are not sorted by name"))
        }
    }
}

impl Message for ValuesRequest {
    fn check(&self) -> Result<(), DataError> {
        check_range(self.from, self.to)?;
        if self.tags.len() > MAX_TAGS {
            return Err(DataError::Invalid("there are too many tags"));
        }
        if self.points == 0 || self.points > MAX_POINTS {
            return Err(DataError::Invalid("the number of points is not possible"));
        }
        Ok(())
    }
}

impl Message for Values {
    fn check(&self) -> Result<(), DataError> {
        self.series.iter().flatten().try_for_each(Series::check)
    }
}

impl Message for View {
    fn check(&self) -> Result<(), DataError> {
        check_range(self.from, self.to)?;
        if self.tags.len() > MAX_TAGS {
            return Err(DataError::Invalid("there are too many tags"));
        }
        Ok(())
    }
}

impl Series {
    fn check(&self) -> Result<(), DataError> {
        if self.low.len() != self.times.len() || self.high.len() != self.times.len() {
            return Err(DataError::Invalid("some points have no value"));
        }
        if !self.times.is_sorted_by(|a, b| a < b) {
            return Err(DataError::Invalid("the times are not in order"));
        }
        let is_possible = |(low, high): (&f64, &f64)| {
            (low.is_nan() && high.is_nan()) || (low <= high && low.is_finite() && high.is_finite())
        };
        if !self.low.iter().zip(&self.high).all(is_possible) {
            return Err(DataError::Invalid("a lowest value is above the highest"));
        }
        Ok(())
    }
}

/// So that nobody has to think of overflows: differences and sums of such times always fit.
fn check_range(from: Time, to: Time) -> Result<(), DataError> {
    const LIMIT: Time = Time::MAX / 4;
    if from >= to {
        return Err(DataError::Invalid("the time range is empty"));
    }
    if from < -LIMIT || to > LIMIT {
        return Err(DataError::Invalid("the time range is not possible"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod lib_tests;
