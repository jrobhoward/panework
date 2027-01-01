//! Times as the user knows them: in the time zone of the computer.

use historian_data::{SECOND, Time};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;

const MINUTE: Time = 60 * SECOND;
const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;
/// No time axis needs more, and nothing may keep it from ending.
const MAX_MARKS: usize = 500;

/// The distance from one mark of a time axis to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Less than a day, and a day is a multiple of it.
    Micros(Time),
    /// Counted from the first of each month.
    Days(i8),
    /// Counted from January. Years are multiples of 12.
    Months(i16),
}

const STEPS: [Step; 38] = {
    use Step::{Days, Micros, Months};
    const MILLISECOND: Time = SECOND / 1000;
    [
        Micros(MILLISECOND),
        Micros(2 * MILLISECOND),
        Micros(5 * MILLISECOND),
        Micros(10 * MILLISECOND),
        Micros(20 * MILLISECOND),
        Micros(50 * MILLISECOND),
        Micros(100 * MILLISECOND),
        Micros(200 * MILLISECOND),
        Micros(500 * MILLISECOND),
        Micros(SECOND),
        Micros(2 * SECOND),
        Micros(5 * SECOND),
        Micros(10 * SECOND),
        Micros(15 * SECOND),
        Micros(30 * SECOND),
        Micros(MINUTE),
        Micros(2 * MINUTE),
        Micros(5 * MINUTE),
        Micros(10 * MINUTE),
        Micros(15 * MINUTE),
        Micros(30 * MINUTE),
        Micros(HOUR),
        Micros(2 * HOUR),
        Micros(3 * HOUR),
        Micros(6 * HOUR),
        Micros(12 * HOUR),
        Days(1),
        Days(2),
        Days(7),
        Months(1),
        Months(3),
        Months(6),
        Months(12),
        Months(24),
        Months(60),
        Months(120),
        Months(240),
        Months(600),
    ]
};

impl Step {
    /// The shortest step that is at least this long, or the longest one.
    pub(crate) fn at_least(length: f64) -> Self {
        let step = STEPS
            .into_iter()
            .find(|step| step.length() as f64 >= length);
        step.unwrap_or(Self::Months(600))
    }

    /// About how long it is.
    pub(crate) fn length(self) -> Time {
        match self {
            Self::Micros(micros) => micros,
            Self::Days(days) => DAY * Time::from(days),
            Self::Months(months) => 30 * DAY * Time::from(months),
        }
    }
}

/// Knows the time zone.
#[derive(Debug)]
pub(crate) struct Clock {
    zone: TimeZone,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            zone: TimeZone::system(),
        }
    }
}

impl Clock {
    /// Round times from `from` to `to`, for the lines of a time axis.
    pub(crate) fn marks(&self, from: Time, to: Time, step: Step) -> Vec<Time> {
        let mut marks = Vec::new();
        let Some(start) = self.local(from) else {
            return marks;
        };
        let mut next = first(start, step);
        while let Some(local) = next
            && marks.len() < MAX_MARKS
        {
            next = following(local, step);
            let Ok(time) = self.zone.to_timestamp(local) else {
                break;
            };
            let time = time.as_microsecond();
            if time > to {
                break;
            }
            // When the clock is put forward, two local times can be the same one.
            if time >= from && marks.last().is_none_or(|last| *last < time) {
                marks.push(time);
            }
        }
        marks
    }

    /// What a time axis with this step says at `time`.
    pub(crate) fn mark(&self, time: Time, step: Step) -> String {
        let Some(local) = self.local(time) else {
            return String::new();
        };
        let is_midnight = local.time() == Date::MIN.at(0, 0, 0, 0).time();
        let format = match step {
            Step::Months(months) if months >= 12 || local.month() == 1 => "%Y",
            Step::Months(_) => "%b",
            Step::Days(_) => "%b %-d",
            Step::Micros(_) if is_midnight => "%b %-d",
            Step::Micros(micros) if micros >= MINUTE => "%H:%M",
            Step::Micros(micros) if micros >= SECOND => "%H:%M:%S",
            Step::Micros(_) => "%H:%M:%S%.3f",
        };
        local.strftime(format).to_string()
    }

    /// A range in full, such as `2026-12-30 13:00:00 – 14:00:00`.
    pub(crate) fn range(&self, from: Time, to: Time) -> String {
        let (Some(from), Some(to)) = (self.local(from), self.local(to)) else {
            return String::new();
        };
        let format = if from.date() == to.date() {
            "%H:%M:%S"
        } else {
            "%Y-%m-%d %H:%M:%S"
        };
        let from = from.strftime("%Y-%m-%d %H:%M:%S");
        format!("{from} – {}", to.strftime(format))
    }

    /// A time in full, such as `2026-12-30 13:00:00`. Fractions of a second are only there if the range is short.
    pub(crate) fn text(&self, time: Time, length: Time) -> String {
        let format = if length < MINUTE {
            "%Y-%m-%d %H:%M:%S%.3f"
        } else {
            "%Y-%m-%d %H:%M:%S"
        };
        let local = self.local(time);
        local.map_or_else(String::new, |local| local.strftime(format).to_string())
    }

    /// Reads a date and a time as people write them, without a time zone. Without the time, it is midnight. Without the
    /// date, it is the one of `near`.
    pub(crate) fn parse(&self, text: &str, near: Time) -> Option<Time> {
        let text = text.trim();
        let local = match text.parse::<DateTime>() {
            Ok(local) => local,
            Err(_) => self.local(near)?.date().to_datetime(text.parse().ok()?),
        };
        Some(self.zone.to_timestamp(local).ok()?.as_microsecond())
    }

    fn local(&self, time: Time) -> Option<DateTime> {
        let time = Timestamp::from_microsecond(time).ok()?;
        Some(self.zone.to_datetime(time))
    }
}

/// The last mark that is not after `start`.
fn first(start: DateTime, step: Step) -> Option<DateTime> {
    let date = start.date();
    match step {
        Step::Micros(step) => {
            let micros = micros_of_day(start);
            at(date, micros - micros % step.max(1))
        }
        Step::Days(_) => Some(date.first_of_month().at(0, 0, 0, 0)),
        Step::Months(step) => {
            let step = step.max(1);
            let months = i32::from(date.year()) * 12 + i32::from(date.month()) - 1;
            month(months - months.rem_euclid(i32::from(step)))
        }
    }
}

fn following(local: DateTime, step: Step) -> Option<DateTime> {
    let date = local.date();
    match step {
        Step::Micros(step) => match micros_of_day(local) + step.max(1) {
            DAY.. => at(date.tomorrow().ok()?, 0),
            micros => at(date, micros),
        },
        Step::Days(step) => {
            let day = date.day() + step.max(1);
            // Not right before the first of the next month.
            if day + step / 2 <= date.days_in_month() {
                Some(
                    Date::new(date.year(), date.month(), day)
                        .ok()?
                        .at(0, 0, 0, 0),
                )
            } else {
                Some(date.last_of_month().tomorrow().ok()?.at(0, 0, 0, 0))
            }
        }
        Step::Months(step) => {
            let months = i32::from(date.year()) * 12 + i32::from(date.month()) - 1;
            month(months + i32::from(step.max(1)))
        }
    }
}

/// The start of a month, counted from the year 0.
fn month(number: i32) -> Option<DateTime> {
    let year = i16::try_from(number.div_euclid(12)).ok()?;
    let month = i8::try_from(number.rem_euclid(12) + 1).ok()?;
    Some(Date::new(year, month, 1).ok()?.at(0, 0, 0, 0))
}

fn micros_of_day(local: DateTime) -> Time {
    let time = local.time();
    Time::from(time.hour()) * HOUR
        + Time::from(time.minute()) * MINUTE
        + Time::from(time.second()) * SECOND
        + Time::from(time.subsec_nanosecond()) / 1000
}

fn at(date: Date, micros: Time) -> Option<DateTime> {
    let hour = i8::try_from(micros / HOUR).ok()?;
    let minute = i8::try_from(micros % HOUR / MINUTE).ok()?;
    let second = i8::try_from(micros % MINUTE / SECOND).ok()?;
    let nanos = i32::try_from(micros % SECOND * 1000).ok()?;
    let is_valid = (0..24).contains(&hour);
    is_valid.then(|| date.at(hour, minute, second, nanos))
}

#[cfg(test)]
#[path = "time_tests.rs"]
pub(crate) mod time_tests;
