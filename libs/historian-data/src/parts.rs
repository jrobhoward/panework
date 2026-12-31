use crate::{SECOND, Time};

/// How a time range is divided when a tag has more values than the points that were asked for.
///
/// Parts begin at round times, whatever the range is. So a chart does not flicker when the user moves it. The first one
/// is shorter, since it begins with the range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    from: Time,
    /// `None` if there is only one part.
    step: Option<Time>,
}

impl Parts {
    /// Divides a range into `points` parts at most. The range must not be empty, and `points` is at least 1.
    #[must_use]
    pub fn new(from: Time, to: Time, points: usize) -> Self {
        // One less, since there can be an incomplete part at each end.
        let parts = Time::try_from(points.saturating_sub(1)).unwrap_or(Time::MAX);
        let least = to.saturating_sub(from).checked_div(parts);
        Self {
            from,
            step: least.map(|least| round_step(least.saturating_add(1))),
        }
    }

    /// How long a part is, apart from the first and the last one. `None` if there is only one.
    #[must_use]
    pub fn step(&self) -> Option<Time> {
        self.step
    }

    /// When the part with this time begins. The time has to be in the range.
    #[must_use]
    pub fn start(&self, time: Time) -> Time {
        let start = self.step.map(|step| {
            let after_start = time.rem_euclid(step);
            time.saturating_sub(after_start)
        });
        start.map_or(self.from, |start| start.max(self.from))
    }
}

/// The shortest round length of time that is at least this long: one that goes into the next larger unit, or a number of
/// days.
fn round_step(least: Time) -> Time {
    const MINUTE: Time = 60 * SECOND;
    const HOUR: Time = 60 * MINUTE;
    const DAY: Time = 24 * HOUR;
    let least = least.max(1);
    let decimal = (0..6).flat_map(|power| [1, 2, 5].map(|digit| digit * 10_i64.pow(power)));
    let sixtieths = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30];
    let seconds = sixtieths.map(|count| count * SECOND);
    let minutes = sixtieths.map(|count| count * MINUTE);
    let hours = [1, 2, 3, 4, 6, 8, 12].map(|count| count * HOUR);
    let mut steps = decimal.chain(seconds).chain(minutes).chain(hours);
    let days = || {
        let count = least / DAY + Time::from(least % DAY > 0);
        count.saturating_mul(DAY)
    };
    steps.find(|step| *step >= least).unwrap_or_else(days)
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod parts_tests;
