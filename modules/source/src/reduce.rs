use historian_data::{Parts, Series, Time};

/// A value at a time. `None` begins a gap, in which nothing was measured.
pub(crate) type Sample = (Time, Option<f64>);

/// Collects the values of a time range, and keeps only the lowest and the highest in each part of it if there are more
/// than `points`. It never holds many more than that.
#[derive(Debug)]
pub(crate) struct Reducer {
    from: Time,
    points: usize,
    parts: Parts,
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
        Self {
            from,
            points,
            parts: Parts::new(from, to, points),
            is_reduced: false,
            list: Vec::new(),
        }
    }

    /// Adds a value of the range. Its time comes after that of the last one.
    pub(crate) fn add(&mut self, (time, value): Sample) {
        let value = value.unwrap_or(f64::NAN);
        self.add_point(Point {
            time,
            low: value,
            high: value,
        });
    }

    fn add_point(&mut self, point: Point) {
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

    /// Adds what the range has already, before anything else. It has to be the answer to a request for the same range and
    /// as many points, without values after it. Returns the last value before the range.
    pub(crate) fn add_series(&mut self, series: &Series) -> Option<Sample> {
        self.is_reduced = series.is_reduced;
        let mut before = None;
        let values = series.low.iter().zip(&series.high);
        for (time, (low, high)) in series.times.iter().zip(values) {
            let (time, low, high) = (*time, *low, *high);
            if time < self.from {
                before = Some((time, Some(low).filter(|low| !low.is_nan())));
            } else {
                self.add_point(Point { time, low, high });
            }
        }
        before
    }

    /// Adds a point to the part of the range that it is in.
    fn merge(&mut self, mut point: Point) {
        point.time = self.parts.start(point.time);
        match self.list.last_mut() {
            Some(last) if last.time == point.time => {
                // Takes the number if the other one is NaN. So a part is a gap only if it has no value at all.
                last.low = last.low.min(point.low);
                last.high = last.high.max(point.high);
            }
            _ => self.list.push(point),
        }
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

#[cfg(test)]
#[path = "reduce_tests.rs"]
mod reduce_tests;
