#![allow(non_snake_case)]

use historian_data::{Message, Values};
use proptest::prelude::*;

use super::*;

fn reduce(from: Time, to: Time, points: usize, samples: &[Sample]) -> Series {
    let mut reducer = Reducer::new(from, to, points);
    for sample in samples {
        reducer.add(*sample);
    }
    reducer.finish("", None, None)
}

#[test]
fn finish____few_values____are_kept_as_they_are() {
    let mut reducer = Reducer::new(10, 20, 2);
    reducer.add((12, Some(1.0)));
    reducer.add((15, Some(3.0)));

    let series = reducer.finish("bar", Some((8, Some(5.0))), Some((21, Some(6.0))));

    assert_eq!(series.unit, "bar");
    assert!(!series.is_reduced);
    assert_eq!(series.times, [8, 12, 15, 21]);
    assert_eq!(series.low, [5.0, 1.0, 3.0, 6.0]);
    assert_eq!(series.high, series.low);
}

#[test]
fn finish____more_values_than_points____each_part_has_its_lowest_and_highest() {
    let samples = [3.0, 1.0, 2.0, 9.0, 7.0, 8.0];
    let samples: Vec<Sample> = (0..).zip(samples.map(Some)).collect();

    let series = reduce(0, 6, 4, &samples);

    // More than two each, since the next round length after that is five.
    assert!(series.is_reduced);
    assert_eq!(series.times, [0, 5]);
    assert_eq!(series.low, [1.0, 8.0]);
    assert_eq!(series.high, [9.0, 8.0]);
}

#[test]
fn finish____gaps____stay_only_where_nothing_was_measured() {
    let samples = [Some(1.0), None, None, None, None, Some(2.0)];
    let samples: Vec<Sample> = (0..).zip(samples).collect();

    let series = reduce(0, 6, 5, &samples);

    assert_eq!(series.times, [0, 2, 4]);
    assert_eq!((series.low[0], series.high[2]), (1.0, 2.0));
    assert!(series.low[1].is_nan() && series.high[1].is_nan());
}

#[test]
fn finish____range_is_moved____parts_stay_where_they_are() {
    let samples = |from: Time| (from..from + 100).map(|time| (time, Some(time as f64)));

    let one = reduce(1003, 1103, 20, &samples(1003).collect::<Vec<_>>());
    let other = reduce(1017, 1117, 20, &samples(1017).collect::<Vec<_>>());

    assert_eq!(one.times[..4], [1003, 1010, 1020, 1030]);
    assert_eq!(other.times[..3], [1017, 1020, 1030]);
    assert_eq!(one.high[2..8], other.high[1..7]);
}

#[test]
fn round_step____any_length____is_not_much_longer() {
    const HOUR: Time = 3600 * SECOND;
    let cases = [
        (0, 1),
        (3, 5),
        (200_001, 500_000),
        (1_800_000, 2 * SECOND),
        (31 * SECOND, 60 * SECOND),
        (13 * HOUR, 24 * HOUR),
        (49 * HOUR, 72 * HOUR),
    ];

    for (least, expected) in cases {
        assert_eq!(round_step(least), expected, "{least}");
    }
    assert_eq!(round_step(Time::MAX), Time::MAX);
}

proptest! {
    /// Compares with a slow way that is easy to understand, and checks that others accept the result.
    #[test]
    fn finish____any_values____no_extreme_is_lost(
        from in -1000_i64..1000,
        steps in proptest::collection::vec((1_i64..50, proptest::option::weighted(0.9, -5.0..5.0_f64)), 1..200),
        points in 1_usize..50,
    ) {
        let mut time = from - 1;
        let samples: Vec<Sample> = steps
            .iter()
            .map(|(step, value)| { time += step; (time, *value) })
            .collect();
        let to = time + 1;

        let series = reduce(from, to, points, &samples);

        prop_assert!(series.times.len() <= points);
        prop_assert_eq!(series.is_reduced, samples.len() > points);
        for (index, start) in series.times.iter().enumerate() {
            let end = series.times.get(index + 1).copied().unwrap_or(to);
            let values = samples.iter().filter(|(time, _)| (*start..end).contains(time));
            let values: Vec<f64> = values.filter_map(|(_, value)| *value).collect();
            let low = values.iter().copied().fold(f64::NAN, f64::min);
            let high = values.iter().copied().fold(f64::NAN, f64::max);
            prop_assert_eq!(low.to_bits(), series.low[index].to_bits());
            prop_assert_eq!(high.to_bits(), series.high[index].to_bits());
        }
        let values = Values { series: vec![Some(series)] };
        prop_assert!(Values::decode(&values.encode()).is_ok());
    }
}
