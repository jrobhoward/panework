use egui_plot::PlotPoint;
use historian_data::{Fetch, Message, SECOND, Series, Time, Values, ValuesRequest};
use modshell_sdk::RequestId;
use serde::{Deserialize, Serialize};

/// Tags in one chart, at most. There are no more colours that people can tell apart.
pub(crate) const MAX_LINES: usize = 8;
/// The shortest time range.
const MIN_LENGTH: Time = SECOND / 100;
/// No chart shows anything after this, which is in the year 2286. Nor before 1970.
const LATEST: Time = 10_000_000_000 * SECOND;
/// How often a chart that follows the time moves. In between, it moves by one point.
const SHORTEST_STEP: Time = SECOND;
const LONGEST_STEP: Time = 5 * SECOND;
/// What a new chart shows.
const DEFAULT_LENGTH: Time = 3600 * SECOND;

/// What a chart shows, and the values as far as they are there.
#[derive(Debug, Default)]
pub(crate) struct Chart {
    setup: Setup,
    pub(crate) fetch: Fetch<RequestId>,
    lines: Vec<Line>,
    /// The time that the pointer is at.
    pub(crate) pointer: Option<Time>,
    /// Why there are no values for what is wanted now.
    pub(crate) problem: Option<String>,
}

/// The part of a chart that is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Setup {
    pub(crate) tags: Vec<ChartTag>,
    pub(crate) from: Time,
    pub(crate) to: Time,
    /// Whether the range moves on with the time. It ends now then.
    #[serde(default)]
    pub(crate) follows: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChartTag {
    pub(crate) name: String,
    /// Which colour it has. It keeps that when others are removed.
    pub(crate) color: usize,
}

/// The values of a tag, ready to be drawn.
#[derive(Debug)]
pub(crate) struct Line {
    pub(crate) name: String,
    /// `None` if the source does not know the tag.
    pub(crate) series: Option<Series>,
    /// Pieces without a gap.
    pub(crate) pieces: Vec<Vec<PlotPoint>>,
    /// The lowest and the highest value, if there is one.
    pub(crate) extremes: Option<(f64, f64)>,
}

impl Chart {
    /// Shows the last hour.
    pub(crate) fn new(now: Time) -> Self {
        Self::from(Setup {
            tags: Vec::new(),
            from: now - DEFAULT_LENGTH,
            to: now,
            follows: false,
        })
    }

    pub(crate) fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Adds tags that are not there yet. Returns how many had no place.
    pub(crate) fn add<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) -> usize {
        let mut left_out = 0;
        for name in names {
            let tags = &mut self.setup.tags;
            if tags.iter().any(|tag| tag.name == name) {
                continue;
            }
            let is_free = |color: &usize| tags.iter().all(|tag| tag.color != *color);
            match (0..MAX_LINES).find(is_free) {
                Some(color) => tags.push(ChartTag {
                    name: name.to_owned(),
                    color,
                }),
                None => left_out += 1,
            }
        }
        left_out
    }

    /// Shows another time range, or the nearest one that is possible.
    pub(crate) fn set_range(&mut self, from: Time, to: Time) {
        let length = to.saturating_sub(from).clamp(MIN_LENGTH, LATEST);
        self.setup.from = from.clamp(0, LATEST - length);
        self.setup.to = self.setup.from + length;
    }

    /// Moves the range to now, and has it move on with the time from there. Or stops that.
    pub(crate) fn set_follows(&mut self, follows: bool, now: Time) {
        self.setup.follows = follows;
        if follows {
            self.set_range(now - self.length(), now);
        }
    }

    /// Moves a range that follows the time, if the last time was long enough ago for a chart with this many points.
    /// Returns how long to wait for the next time. `None` if the chart does not follow the time.
    pub(crate) fn follow(&mut self, now: Time, points: u32) -> Option<Time> {
        if !self.setup.follows {
            return None;
        }
        // Each step asks the source for all values. Less than a point would hardly be seen, but in a chart of a day, the
        // user would wait for new values for too long.
        let step = self.length() / Time::from(points.max(1));
        let step = step.clamp(SHORTEST_STEP, LONGEST_STEP);
        // The clock of the computer can also be set back.
        if now >= self.setup.to.saturating_add(step) || now < self.setup.to {
            self.set_range(now - self.length(), now);
        }
        Some((self.setup.to + step - now).clamp(1, step))
    }

    /// Moves the range by a part of its length. Later is positive. The chart does not follow the time any more.
    pub(crate) fn pan(&mut self, part: f64) {
        let by = scaled(self.length(), part);
        self.setup.follows &= by == 0;
        self.set_range(
            self.setup.from.saturating_add(by),
            self.setup.to.saturating_add(by),
        );
    }

    /// Shows `factor` times as much. The time at `place`, from 0 to 1, stays where it is. If the chart follows the time,
    /// that is always the end.
    pub(crate) fn zoom(&mut self, factor: f64, place: f64) {
        let place = if self.setup.follows { 1.0 } else { place };
        let length = self.length();
        let new = scaled(length, factor).clamp(MIN_LENGTH, LATEST);
        let from = self.setup.from + scaled(length - new, place);
        self.set_range(from, from.saturating_add(new));
    }

    /// How much time the chart shows.
    pub(crate) fn length(&self) -> Time {
        self.setup.to - self.setup.from
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.setup.tags.retain(|tag| tag.name != name);
        self.lines.retain(|line| line.name != name);
    }

    /// The request for what should be shown, with about this many values for each tag. `None` without tags.
    pub(crate) fn wanted(&self, points: u32) -> Option<ValuesRequest> {
        let tags = self.setup.tags.iter().map(|tag| tag.name.clone());
        let request = ValuesRequest {
            tags: tags.collect(),
            from: self.setup.from,
            to: self.setup.to,
            points,
        };
        (!request.tags.is_empty()).then_some(request)
    }

    /// Takes the answer to a request for these tags.
    pub(crate) fn show(&mut self, tags: Vec<String>, answer: Result<Values, String>) {
        match answer {
            Ok(values) if values.series.len() == tags.len() => {
                let is_wanted = |name: &str| self.setup.tags.iter().any(|tag| tag.name == name);
                let lines = tags.into_iter().zip(values.series);
                let lines = lines.filter(|(name, _)| is_wanted(name));
                self.lines = lines
                    .map(|(name, series)| Line::new(name, series))
                    .collect();
                self.problem = None;
            }
            Ok(_) => self.problem = Some("the source has sent something else".to_owned()),
            Err(error) => self.problem = Some(error),
        }
    }

    pub(crate) fn line(&self, name: &str) -> Option<&Line> {
        self.lines.iter().find(|line| line.name == name)
    }

    /// The units in the chart, in the order of the tags. Each has a scale of its own.
    pub(crate) fn units(&self) -> Vec<&str> {
        let mut units = Vec::new();
        for tag in &self.setup.tags {
            let line = self.line(&tag.name);
            let series = line.and_then(|line| line.series.as_ref());
            if let Some(series) = series
                && !units.contains(&series.unit.as_str())
            {
                units.push(series.unit.as_str());
            }
        }
        units
    }

    /// The lines with this unit, with the numbers of their colours.
    pub(crate) fn lines_with(&self, unit: &str) -> impl Iterator<Item = (usize, &Line)> {
        self.setup.tags.iter().filter_map(move |tag| {
            let line = self.line(&tag.name)?;
            let series = line.series.as_ref()?;
            (series.unit == unit).then_some((tag.color, line))
        })
    }

    /// What the tab says.
    pub(crate) fn title(&self) -> String {
        let last_part = |tag: &ChartTag| {
            let part = tag.name.rsplit('/').find(|part| !part.is_empty());
            part.unwrap_or(&tag.name).to_owned()
        };
        match &self.setup.tags[..] {
            [] => "Chart".to_owned(),
            [tag] => last_part(tag),
            [tag, others @ ..] => format!("{} and {} more", last_part(tag), others.len()),
        }
    }
}

impl From<Setup> for Chart {
    fn from(setup: Setup) -> Self {
        Self {
            setup,
            ..Self::default()
        }
    }
}

impl Setup {
    /// Whether everything is in the limits. It could come from a file that something else has changed.
    pub(crate) fn is_valid(&self) -> bool {
        let is_new = |(index, tag): (usize, &ChartTag)| {
            let before = &self.tags[..index];
            let is_known = |other: &ChartTag| other.name == tag.name || other.color == tag.color;
            tag.color < MAX_LINES && !before.iter().any(is_known)
        };
        let request = ValuesRequest {
            tags: vec![String::new()],
            from: self.from,
            to: self.to,
            points: 1,
        };
        request.check().is_ok() && self.tags.iter().enumerate().all(is_new)
    }
}

impl Line {
    fn new(name: String, series: Option<Series>) -> Self {
        let mut pieces = vec![Vec::new()];
        let mut extremes: Option<(f64, f64)> = None;
        let values = series.iter().flat_map(|series| {
            let values = series.low.iter().zip(&series.high);
            series.times.iter().zip(values)
        });
        for (time, (low, high)) in values {
            let time = *time as f64;
            if low.is_nan() || high.is_nan() {
                pieces.push(Vec::new());
                continue;
            }
            extremes = Some(match extremes {
                Some((lowest, highest)) => (lowest.min(*low), highest.max(*high)),
                None => (*low, *high),
            });
            let Some(piece) = pieces.last_mut() else {
                continue;
            };
            let last = piece.last().map(|point: &PlotPoint| point.y);
            if low.to_bits() == high.to_bits() {
                piece.push(PlotPoint::new(time, *low));
            } else {
                // The nearer one first, which leaves out needless lines up and down.
                let is_high_nearer =
                    last.is_some_and(|last| (last - high).abs() < (last - low).abs());
                let (first, second) = if is_high_nearer {
                    (high, low)
                } else {
                    (low, high)
                };
                piece.push(PlotPoint::new(time, *first));
                piece.push(PlotPoint::new(time, *second));
            }
        }
        pieces.retain(|piece| !piece.is_empty());
        Self {
            name,
            series,
            pieces,
            extremes,
        }
    }

    /// The lowest and highest value at a time. `None` if nothing was measured then.
    pub(crate) fn at(&self, time: Time) -> Option<(f64, f64)> {
        let times = &self.series.as_ref()?.times;
        let index = self.last_point(time)?;
        // The last value counts for as long as the one before it did. After that, the next one is missing.
        if index + 1 == times.len()
            && let Some(before) = index.checked_sub(1)
            && time - times[index] > times[index] - times[before]
        {
            return None;
        }
        self.point(index)
    }

    /// The same for the last value before a time, however long ago that was.
    pub(crate) fn last_before(&self, time: Time) -> Option<(f64, f64)> {
        self.point(self.last_point(time - 1)?)
    }

    fn last_point(&self, time: Time) -> Option<usize> {
        let times = &self.series.as_ref()?.times;
        times.partition_point(|other| *other <= time).checked_sub(1)
    }

    fn point(&self, index: usize) -> Option<(f64, f64)> {
        let series = self.series.as_ref()?;
        let (low, high) = (*series.low.get(index)?, *series.high.get(index)?);
        (!low.is_nan() && !high.is_nan()).then_some((low, high))
    }
}

/// Rounded, and at the limit if it is too much.
fn scaled(time: Time, factor: f64) -> Time {
    #[allow(clippy::cast_possible_truncation, reason = "stops at the limits")]
    let time = (time as f64 * factor).round() as Time;
    time
}

#[cfg(test)]
#[path = "chart_tests.rs"]
mod chart_tests;
