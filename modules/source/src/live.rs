//! The values that have come in since the program started, in memory.

use std::collections::{BTreeMap, VecDeque};

use historian_data::{Parts, Series, Tag, TagList, Time, Values, ValuesRequest};

use crate::reduce::{Reducer, Sample};

/// Values that are kept, of all tags together. Each takes 24 bytes.
const MAX_VALUES: usize = 2_000_000;
/// The same for one tag. With five values in a second, this is a bit more than an hour.
const MAX_FOR_TAG: usize = 20_000;

/// What each tag had at which time. Older values are dropped when there are too many.
#[derive(Debug, Default)]
pub(crate) struct Live {
    tags: BTreeMap<String, Track>,
    /// When something was added last. Later additions come after that, whatever the clock says.
    last: Time,
}

/// The values of a tag, one after another. A value that stays the same is only there twice: when it was first seen, and
/// when it was seen last. The same goes for gaps.
#[derive(Debug, Default)]
struct Track(VecDeque<Sample>);

impl Live {
    /// Adds what all tags have now. `None` stands for one that can't be measured, and so do tags that are missing.
    /// Returns whether there are new tags.
    pub(crate) fn add(&mut self, now: Time, values: &BTreeMap<String, Option<f64>>) -> bool {
        self.last = now.max(self.last + 1);
        let before = self.tags.len();
        for name in values.keys() {
            if !self.tags.contains_key(name) {
                self.tags.insert(name.clone(), Track::default());
            }
        }
        let most = (MAX_VALUES / self.tags.len().max(1)).clamp(2, MAX_FOR_TAG);
        for (name, track) in &mut self.tags {
            let value = values.get(name).copied().flatten();
            track.add((self.last, value.filter(|value| value.is_finite())), most);
        }
        self.tags.len() > before
    }

    /// Begins a gap in all tags, since nothing more comes in.
    pub(crate) fn interrupt(&mut self, now: Time) {
        self.add(now, &BTreeMap::new());
    }

    /// Adds the tags that the list does not have yet. It has to be sorted.
    pub(crate) fn add_tags(&self, list: &mut TagList) {
        let is_new = |name: &&String| {
            let place = list.tags.binary_search_by(|tag| tag.name.cmp(name));
            place.is_err()
        };
        let new = self.tags.keys().filter(is_new).map(|name| Tag {
            name: name.clone(),
            unit: String::new(),
            description: "Current values from bulkhead".to_owned(),
        });
        let new: Vec<Tag> = new.collect();
        list.tags.extend(new);
        list.tags.sort_by(|a, b| a.name.cmp(&b.name));
    }

    /// Goes on with what came in after the stored values. They have to be the answer to this request.
    pub(crate) fn add_values(&self, request: &ValuesRequest, values: &mut Values) {
        for (name, series) in request.tags.iter().zip(&mut values.series) {
            if let Some(track) = self.tags.get(name) {
                let stored = series.take().unwrap_or_default();
                *series = Some(track.after(stored, request));
            }
        }
    }
}

impl Track {
    fn add(&mut self, sample: Sample, most: usize) {
        let samples = &mut self.0;
        let has_same = |back: usize| {
            let index = samples.len().checked_sub(back);
            let other = index.and_then(|index| samples.get(index));
            other.is_some_and(|other| other.1 == sample.1)
        };
        if has_same(1) && has_same(2) {
            samples.pop_back();
        }
        // A gap at the start says nothing.
        if !samples.is_empty() || sample.1.is_some() {
            samples.push_back(sample);
        }
        while samples.len() > most {
            samples.pop_front();
        }
    }

    /// The stored values, and those that came in after the last one of them.
    fn after(&self, stored: Series, request: &ValuesRequest) -> Series {
        let (from, to) = (request.from, request.to);
        let last_stored = stored.times.last().copied();
        if last_stored.is_some_and(|last| last >= to) {
            // The nearest value after the range is a stored one, so nothing is missing in it.
            return stored;
        }
        let first = last_stored.map_or(0, |last| self.count_until(last));
        let start = first.max(self.count_until(from - 1));
        let end = start.max(self.count_until(to - 1));
        let before = start.checked_sub(1).filter(|index| *index >= first);
        let before = before.and_then(|index| self.0.get(index)).copied();
        let after = self.0.get(end).copied();

        let points = usize::try_from(request.points).unwrap_or(1).max(1);
        let parts = Parts::new(from, to, points);
        let mut reducer = Reducer::new(from, to, points);
        let stored_before = reducer.add_series(&stored);
        let mut samples = self.0.range(start..end).peekable();
        while let Some((time, value)) = samples.next() {
            reducer.add((*time, *value));
            // A gap that begins in a part with a value would vanish if each part becomes one point. So it goes on in the
            // next part, unless that has a value again.
            let next = samples.peek().map(|(time, _)| parts.start(*time));
            if value.is_none()
                && let (Some(next), Some(step)) = (next, parts.step())
            {
                let part = parts.start(parts.start(*time).saturating_add(step));
                if *time < part && part < next {
                    reducer.add((part, None));
                }
            }
        }
        reducer.finish(&stored.unit, before.or(stored_before), after)
    }

    /// How many values there are until a time, and at it.
    fn count_until(&self, time: Time) -> usize {
        self.0.partition_point(|sample| sample.0 <= time)
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod live_tests;
