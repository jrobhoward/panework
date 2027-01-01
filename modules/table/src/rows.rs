use historian_data::{SECOND, Series, Time, Values, ValuesRequest};
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// The values of several tags, with a row for each time at which one of them has a value.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    pub(crate) columns: Vec<Column>,
    times: Vec<Time>,
    /// Whether times need more than whole seconds to be told apart.
    has_fractions: bool,
}

#[derive(Debug)]
pub(crate) struct Column {
    pub(crate) tag: String,
    /// `None` if the source does not know the tag.
    pub(crate) series: Option<Series>,
}

/// What is in a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cell {
    /// The tag has no value at this time, but maybe before and after it.
    Empty,
    /// From this time on, nothing was measured.
    Gap,
    Value(f64),
    /// The lowest and the highest of several values.
    Range(f64, f64),
}

impl Rows {
    /// Puts the answer to a request into rows. `None` if it does not fit the request.
    pub(crate) fn new(request: &ValuesRequest, values: Values) -> Option<Self> {
        if values.series.len() != request.tags.len() {
            return None;
        }
        // The source adds the nearest values outside of the range, which a chart needs.
        let is_inside = |time: &Time| (request.from..request.to).contains(time);
        let series = values.series.iter().flatten();
        let times = series.flat_map(|series| series.times.iter().copied());
        let mut times: Vec<Time> = times.filter(is_inside).collect();
        times.sort_unstable();
        times.dedup();
        let columns = request.tags.iter().cloned().zip(values.series);
        // The first one can be where the range begins, which is seldom a round time.
        let later = times.get(1..).unwrap_or_default();
        let has_fractions = later.windows(2).any(|pair| pair[1] - pair[0] < SECOND);
        Some(Self {
            has_fractions,
            columns: columns
                .map(|(tag, series)| Column { tag, series })
                .collect(),
            times,
        })
    }

    pub(crate) fn count(&self) -> usize {
        self.times.len()
    }

    pub(crate) fn time(&self, row: usize) -> Option<Time> {
        self.times.get(row).copied()
    }

    /// The first row that is not before a time.
    pub(crate) fn row_at(&self, time: Time) -> usize {
        self.times.partition_point(|other| *other < time)
    }

    /// When the values of a row were measured, as text without the offset of the zone.
    pub(crate) fn time_text(&self, row: usize, zone: &TimeZone) -> Option<String> {
        let time = Timestamp::from_microsecond(self.time(row)?).ok()?;
        let format = if self.has_fractions {
            "%Y-%m-%d %H:%M:%S%.f"
        } else {
            "%Y-%m-%d %H:%M:%S"
        };
        Some(
            time.to_zoned_datetime(zone.clone())
                .strftime(format)
                .to_string(),
        )
    }

    /// Whether some cells stand for several values.
    pub(crate) fn is_reduced(&self) -> bool {
        self.columns.iter().any(Column::is_reduced)
    }

    /// The table as CSV in the form of RFC 4180. Times are local. The offset of the zone makes them clear when the
    /// clock is put back. It is in a column of its own, since LibreOffice does not take a text with it for a time.
    /// Numbers have a point, whatever the system uses.
    pub(crate) fn csv(&self, zone: &TimeZone) -> String {
        let mut csv = String::from("time,UTC offset");
        for column in &self.columns {
            let unit = column.series.as_ref().map(|series| series.unit.as_str());
            let unit = unit.filter(|unit| !unit.is_empty());
            let unit = unit.map(|unit| format!(" ({unit})")).unwrap_or_default();
            let kinds: &[&str] = if column.is_reduced() {
                &[" lowest", " highest"]
            } else {
                &[""]
            };
            for kind in kinds {
                csv.push(',');
                csv.push_str(&quoted(&format!("{}{kind}{unit}", column.tag)));
            }
        }
        csv.push_str("\r\n");
        for time in &self.times {
            csv.push_str(&time_and_offset(*time, zone));
            for column in &self.columns {
                let [first, second] = match column.at(*time) {
                    Cell::Empty | Cell::Gap => [String::new(), String::new()],
                    Cell::Value(value) => [value.to_string(), value.to_string()],
                    Cell::Range(low, high) => [low.to_string(), high.to_string()],
                };
                csv.push(',');
                csv.push_str(&first);
                if column.is_reduced() {
                    csv.push(',');
                    csv.push_str(&second);
                }
            }
            csv.push_str("\r\n");
        }
        csv
    }
}

impl Column {
    fn is_reduced(&self) -> bool {
        self.series.as_ref().is_some_and(|series| series.is_reduced)
    }

    pub(crate) fn at(&self, time: Time) -> Cell {
        let Some(series) = &self.series else {
            return Cell::Empty;
        };
        let Ok(index) = series.times.binary_search(&time) else {
            return Cell::Empty;
        };
        match (series.low.get(index), series.high.get(index)) {
            (Some(low), Some(high)) if low.is_nan() || high.is_nan() => Cell::Gap,
            (Some(low), Some(high)) if low < high => Cell::Range(*low, *high),
            (Some(value), _) => Cell::Value(*value),
            _ => Cell::Empty,
        }
    }
}

fn quoted(text: &str) -> String {
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// Two columns, such as `2026-12-30T14:05:10,-06:00`.
fn time_and_offset(time: Time, zone: &TimeZone) -> String {
    let Ok(time) = Timestamp::from_microsecond(time) else {
        return ",".to_owned();
    };
    let time = time.to_zoned_datetime(zone.clone());
    time.strftime("%Y-%m-%dT%H:%M:%S%.f,%:z").to_string()
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod rows_tests;
