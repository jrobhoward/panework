#![allow(non_snake_case)]

use historian_data::Message;
use proptest::prelude::*;

use super::*;

/// One tag with these values, one at each time.
fn live(values: &[(Time, Option<f64>)]) -> Live {
    let mut live = Live::default();
    for (time, value) in values {
        live.add(*time, &BTreeMap::from([("a".to_owned(), *value)]));
    }
    live
}

fn request(from: Time, to: Time, points: u32) -> ValuesRequest {
    ValuesRequest {
        tags: vec!["a".to_owned()],
        from,
        to,
        points,
    }
}

/// Stored values with the unit `m`.
fn stored(values: &[(Time, f64)], is_reduced: bool) -> Series {
    let numbers: Vec<f64> = values.iter().map(|(_, value)| *value).collect();
    Series {
        unit: "m".to_owned(),
        is_reduced,
        times: values.iter().map(|(time, _)| *time).collect(),
        low: numbers.clone(),
        high: numbers,
    }
}

fn complete(live: &Live, request: &ValuesRequest, stored: Option<Series>) -> Series {
    let mut values = Values {
        series: vec![stored],
    };
    live.add_values(request, &mut values);
    values.check().unwrap();
    values.series.remove(0).unwrap()
}

/// The times and lowest values. A gap has `None`.
fn lowest(series: &Series) -> Vec<(Time, Option<f64>)> {
    let low = series
        .low
        .iter()
        .map(|low| Some(*low).filter(|low| !low.is_nan()));
    series.times.iter().copied().zip(low).collect()
}

#[test]
fn add_values____after_stored_ones____is_one_line() {
    let live = live(&[
        (10, Some(1.0)),
        (20, Some(2.0)),
        (30, Some(3.0)),
        (40, Some(4.0)),
    ]);

    let series = complete(
        &live,
        &request(5, 35, 10),
        Some(stored(&[(4, 7.0), (15, 8.0)], false)),
    );

    // The first live value is older than the last stored one. The last one is the nearest after the range.
    let expected = [(4, 7.0), (15, 8.0), (20, 2.0), (30, 3.0), (40, 4.0)];
    assert_eq!(
        lowest(&series),
        expected.map(|(time, value)| (time, Some(value)))
    );
    assert_eq!((series.unit.as_str(), series.is_reduced), ("m", false));
}

#[test]
fn add_values____stored_ones_go_beyond_the_range____changes_nothing() {
    let live = live(&[(10, Some(1.0)), (20, Some(2.0))]);
    let stored = stored(&[(4, 7.0), (25, 8.0)], false);

    let series = complete(&live, &request(5, 25, 10), Some(stored.clone()));

    assert_eq!(series, stored);
}

#[test]
fn add_values____tag_is_not_stored____has_only_the_new_ones() {
    let live = live(&[(10, Some(1.0)), (20, Some(2.0)), (30, Some(3.0))]);

    let series = complete(&live, &request(15, 25, 10), None);
    assert_eq!(series.times, [10, 20, 30]);

    // Long before the first one. The tag is known all the same.
    let series = complete(&live, &request(1, 2, 10), None);
    assert_eq!(series.times, [10]);
    let mut values = Values { series: vec![None] };
    Live::default().add_values(&request(1, 2, 10), &mut values);
    assert_eq!(values.series, [None]);
}

#[test]
fn add____same_value_again____is_kept_when_first_and_last_seen() {
    let mut live = live(&[
        (10, Some(1.0)),
        (20, Some(1.0)),
        (30, Some(1.0)),
        (40, Some(2.0)),
    ]);
    live.interrupt(50);
    live.interrupt(60);
    live.interrupt(70);

    let series = complete(&live, &request(0, 100, 10), None);

    let expected = [
        (10, Some(1.0)),
        (30, Some(1.0)),
        (40, Some(2.0)),
        (50, None),
        (70, None),
    ];
    assert_eq!(lowest(&series), expected);
}

/// The clock of the computer can be set back.
#[test]
fn add____clock_goes_back____times_go_on() {
    let live = live(&[(10, Some(1.0)), (5, Some(2.0)), (12, Some(3.0))]);

    let series = complete(&live, &request(0, 100, 10), None);

    assert_eq!(series.times, [10, 11, 12]);
}

#[test]
fn add____too_many_values____drops_the_oldest() {
    let mut track = Track::default();

    for time in 0..10 {
        track.add((time, Some(time as f64)), 4);
    }

    let times: Vec<Time> = track.0.iter().map(|(time, _)| *time).collect();
    assert_eq!(times, [6, 7, 8, 9]);
}

/// The gap begins and ends in parts of the range that have values too.
#[test]
fn add_values____gap_in_a_long_range____can_be_seen() {
    let mut values: Vec<(Time, Option<f64>)> = (0..41)
        .map(|time| (time, Some(1.0 + time as f64)))
        .collect();
    values.push((41, None));
    values.extend((80..100).map(|time| (time, Some(9.0))));

    let series = complete(&live(&values), &request(0, 100, 12), None);

    assert!(series.is_reduced);
    let gaps = lowest(&series)
        .into_iter()
        .filter(|(_, value)| value.is_none());
    assert_eq!(gaps.map(|(time, _)| time).collect::<Vec<_>>(), [50]);
}

#[test]
fn add_values____reduced_stored_ones____share_a_part_with_the_new_ones() {
    let live = live(&[(33, Some(9.0)), (37, Some(1.0)), (45, Some(5.0))]);
    let stored = stored(&[(0, 2.0), (10, 3.0), (20, 4.0), (30, 5.0)], true);

    let series = complete(&live, &request(0, 100, 12), Some(stored));

    assert_eq!(series.times, [0, 10, 20, 30, 40]);
    assert_eq!((series.low[3], series.high[3]), (1.0, 9.0));
}

#[test]
fn add_tags____some_are_stored____each_is_there_once_and_in_order() {
    let mut live = Live::default();
    let values = ["b", "c"].map(|name| (name.to_owned(), Some(1.0)));
    assert!(live.add(1, &BTreeMap::from(values.clone())));
    assert!(!live.add(2, &BTreeMap::from(values)));
    let tag = |name: &str| Tag {
        name: name.to_owned(),
        unit: "m".to_owned(),
        description: String::new(),
    };
    let mut list = TagList {
        tags: vec![tag("a"), tag("c"), tag("d")],
    };

    live.add_tags(&mut list);

    list.check().unwrap();
    let tags = list
        .tags
        .iter()
        .map(|tag| (tag.name.as_str(), tag.unit.as_str()));
    assert_eq!(
        tags.collect::<Vec<_>>(),
        [("a", "m"), ("b", ""), ("c", "m"), ("d", "m")]
    );
}

proptest! {
    /// Whatever comes in, the answer keeps to what the type promises, and has no more points than wanted.
    #[test]
    fn add_values____anything____is_possible(
        samples in prop::collection::vec((0..500_i64, prop::option::of(-5.0..5.0)), 0..200),
        times in prop::collection::btree_set(0..500_i64, 0..60),
        from in 0..400_i64,
        length in 1..200_i64,
        points in 1..40_u32,
    ) {
        let live = live(&samples);
        let request = request(from, from + length, points);
        let mut reducer = Reducer::new(from, from + length, points as usize);
        let inside = times.iter().filter(|time| (from..from + length).contains(time));
        inside.for_each(|time| reducer.add((*time, Some(1.0))));
        let nearest = |time: Option<&Time>| time.map(|time| (*time, Some(1.0)));
        let before = nearest(times.range(..from).next_back());
        let stored = reducer.finish("m", before, nearest(times.range(from + length..).next()));

        let mut values = Values { series: vec![Some(stored)] };
        live.add_values(&request, &mut values);

        prop_assert!(values.check().is_ok(), "{values:?}");
        let times = &values.series[0].as_ref().unwrap().times;
        let inside = times.iter().filter(|time| (from..from + length).contains(time));
        prop_assert!(inside.count() <= points as usize);
        prop_assert!(times.iter().filter(|time| **time < from).count() <= 1);
        prop_assert!(times.iter().filter(|time| **time >= from + length).count() <= 1);
    }
}
