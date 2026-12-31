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

    let series = reduce(0, 6, 2, &samples);

    assert!(series.is_reduced);
    assert_eq!(series.times, [0, 3]);
    assert_eq!(series.low, [1.0, 7.0]);
    assert_eq!(series.high, [3.0, 9.0]);
}

#[test]
fn finish____gaps____stay_only_where_nothing_was_measured() {
    let samples = [Some(1.0), None, None, None, None, Some(2.0)];
    let samples: Vec<Sample> = (0..).zip(samples).collect();

    let series = reduce(0, 6, 3, &samples);

    assert_eq!(series.times, [0, 2, 4]);
    assert_eq!((series.low[0], series.high[2]), (1.0, 2.0));
    assert!(series.low[1].is_nan() && series.high[1].is_nan());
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
