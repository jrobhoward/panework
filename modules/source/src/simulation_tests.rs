#![allow(non_snake_case)]

use historian_data::{Message, TagList, Values};

use super::*;

const NOW: Time = START + 1000 * DAY;
const TEMPERATURE: &str = "Line 1/Boiler/Temperature";

fn series(tag: &str, from: Time, to: Time, points: usize) -> Series {
    let series = Simulation::new().series(tag, (from, to), points, NOW);
    let values = Values {
        series: vec![series],
    };
    // What others would get, and accept.
    let values = Values::decode(&values.encode().unwrap()).unwrap();
    values.series.into_iter().next().flatten().unwrap()
}

#[test]
fn tags____all____are_in_order_and_have_values() {
    let tags = TagList {
        tags: Simulation::new().tags(),
    };

    assert!(TagList::decode(&tags.encode().unwrap()).is_ok());
    for tag in &tags.tags {
        let series = series(&tag.name, NOW - DAY, NOW, 1000);
        assert!(series.times.len() > 500, "{}", tag.name);
        assert_eq!(series.unit, tag.unit);
    }
}

#[test]
fn series____short_range____has_every_value_and_one_on_each_side() {
    let from = NOW - HOUR;

    let series = series(TEMPERATURE, from, from + 5 * SECOND, 100);

    let expected: Vec<Time> = (-1..=5).map(|n| from + n * SECOND).collect();
    assert_eq!(series.times, expected);
    assert!(!series.is_reduced);
}

#[test]
fn series____same_time_in_another_range____has_the_same_value() {
    let short = series(TEMPERATURE, NOW - 100 * SECOND, NOW - 90 * SECOND, 100);
    let long = series(TEMPERATURE, NOW - 200 * SECOND, NOW, 1000);

    let start = long.times.iter().position(|time| *time == short.times[0]);
    let start = start.unwrap();
    assert_eq!(short.low, long.low[start..start + short.low.len()]);
}

#[test]
fn series____long_range____is_reduced() {
    let series = series(TEMPERATURE, NOW - 30 * DAY, NOW, 500);

    assert!(series.is_reduced);
    // Two hours each, which is the next round length.
    assert_eq!(series.times[2] - series.times[1], 2 * HOUR);
    assert!((360..=363).contains(&series.times.len()));
    assert!(
        series
            .low
            .iter()
            .zip(&series.high)
            .any(|(low, high)| low < high)
    );
}

#[test]
fn series____edges_of_history____nothing_before_or_after() {
    let early = series(TEMPERATURE, START - DAY, START + 3 * SECOND, 100);
    let late = series(TEMPERATURE, NOW - 2 * SECOND, NOW + DAY, 100);
    let before = series(TEMPERATURE, START - DAY, START - HOUR, 100);
    let after = series(TEMPERATURE, NOW + HOUR, NOW + DAY, 100);

    assert_eq!(early.times[0], START);
    assert_eq!(late.times.last(), Some(&NOW));
    // The nearest value, so that a line leads there.
    assert_eq!(before.times, [START]);
    assert_eq!(after.times, [NOW]);
}

#[test]
fn series____weather____has_gaps() {
    let series = series("Weather/Temperature", NOW - 30 * DAY, NOW, 50_000);

    let gaps = series.low.iter().filter(|low| low.is_nan()).count();
    assert!(gaps > 0 && gaps < series.low.len() / 2, "{gaps}");
}

#[test]
fn series____unknown_tag____is_none() {
    assert_eq!(
        Simulation::new().series("No/such tag", (0, 1), 1, NOW),
        None
    );
}
