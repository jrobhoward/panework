use historian_data::{SECOND, Series, Time};

/// A value at a time. `None` begins a gap, in which nothing was measured.
pub(crate) type Sample = (Time, Option<f64>);

/// Collects the values of a time range, and keeps only the lowest and the highest in each part of it if there are more
/// than `points`. It never holds many more than that.
///
/// Parts begin at round times, whatever the range is. So a chart does not flicker when the user moves it.
#[derive(Debug)]
pub(crate) struct Reducer {
    from: Time,
    points: usize,
    /// How long a part is. `None` if there is only one.
    step: Option<Time>,
    is_reduced: bool,
    list: Vec<Point>,
}

/// One value or several. Low and high are NaN in a gap.
#[derive(Debug, Clone, Copy)]
struct Point {
    time: Time,
    low: f64,
    high: f64,
}

impl Reducer {
    /// The range must not be empty, and `points` is at least 1.
    pub(crate) fn new(from: Time, to: Time, points: usize) -> Self {
        // One less, since there can be an incomplete part at each end.
        let parts = Time::try_from(points.saturating_sub(1)).unwrap_or(Time::MAX);
        let least = to.saturating_sub(from).checked_div(parts);
        Self {
            from,
            points,
            step: least.map(|least| round_step(least.saturating_add(1))),
            is_reduced: false,
            list: Vec::new(),
        }
    }

    /// Adds a value of the range. Its time comes after that of the last one.
    pub(crate) fn add(&mut self, (time, value): Sample) {
        let value = value.unwrap_or(f64::NAN);
        let point = Point {
            time,
            low: value,
            high: value,
        };
        if self.is_reduced {
            self.merge(point);
        } else {
            self.list.push(point);
            if self.list.len() > self.points {
                self.is_reduced = true;
                for point in std::mem::take(&mut self.list) {
                    self.merge(point);
                }
            }
        }
    }

    /// Adds a point to the part of the range that it is in.
    fn merge(&mut self, mut point: Point) {
        point.time = self.part(point.time);
        match self.list.last_mut() {
            Some(last) if last.time == point.time => {
                // Takes the number if the other one is NaN. So a part is a gap only if it has no value at all.
                last.low = last.low.min(point.low);
                last.high = last.high.max(point.high);
            }
            _ => self.list.push(point),
        }
    }

    /// When the part with this time begins. The first one begins with the range.
    fn part(&self, time: Time) -> Time {
        let start = self.step.map(|step| {
            let after_start = time.rem_euclid(step);
            time.saturating_sub(after_start)
        });
        start.map_or(self.from, |start| start.max(self.from))
    }

    /// Ends the range. `before` and `after` are the nearest values outside of it.
    pub(crate) fn finish(
        self,
        unit: &str,
        before: Option<Sample>,
        after: Option<Sample>,
    ) -> Series {
        let single = |(time, value): Sample| {
            let value = value.unwrap_or(f64::NAN);
            Point {
                time,
                low: value,
                high: value,
            }
        };
        let points = before.map(single).into_iter();
        let points = points.chain(self.list).chain(after.map(single));
        let mut series = Series {
            unit: unit.to_owned(),
            is_reduced: self.is_reduced,
            ..Series::default()
        };
        for Point { time, low, high } in points {
            series.times.push(time);
            series.low.push(low);
            series.high.push(high);
        }
        series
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
#[path = "reduce_tests.rs"]
mod reduce_tests;
