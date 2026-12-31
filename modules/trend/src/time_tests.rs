#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// The middle of the USA, written out so that the tests need no database of time zones.
fn clock() -> Clock {
    Clock {
        zone: TimeZone::posix("CST6CDT,M3.2.0,M11.1.0").unwrap(),
    }
}

fn time(text: &str) -> Time {
    let local: DateTime = text.parse().unwrap();
    clock().zone.to_timestamp(local).unwrap().as_microsecond()
}

fn labels(from: &str, to: &str, step: Step) -> String {
    let clock = clock();
    let marks = clock.marks(time(from), time(to), step);
    let labels: Vec<String> = marks.iter().map(|mark| clock.mark(*mark, step)).collect();
    labels.join(" ")
}

#[rstest]
#[case::milliseconds("2026-05-01T10:00:00.15", "2026-05-01T10:00:00.4", 100.0 * 1000.0,
    "10:00:00.200 10:00:00.300 10:00:00.400")]
#[case::seconds(
    "2026-05-01T10:00:07",
    "2026-05-01T10:00:40",
    12e6,
    "10:00:15 10:00:30"
)]
#[case::hours("2026-05-01T17:00", "2026-05-02T09:00", 5.0 * 3600e6, "18:00 May 2 06:00")]
#[case::days(
    "2026-02-26T12:00",
    "2026-03-02T12:00",
    80e9,
    "Feb 27 Feb 28 Mar 1 Mar 2"
)]
#[case::weeks(
    "2026-01-20T00:00",
    "2026-03-02T00:00",
    4e11,
    "Jan 22 Feb 1 Feb 8 Feb 15 Feb 22 Mar 1"
)]
#[case::months("2025-08-15T00:00", "2026-04-15T00:00", 5e12, "Oct 2026 Apr")]
#[case::years("2019-08-15T00:00", "2026-04-15T00:00", 5e13, "2020 2022 2024 2026")]
fn marks____range____are_round_local_times(
    #[case] from: &str,
    #[case] to: &str,
    #[case] length: f64,
    #[case] expected: &str,
) {
    assert_eq!(labels(from, to, Step::at_least(length)), expected);
}

#[test]
fn marks____clock_is_put_forward____skips_the_missing_hour() {
    let step = Step::Micros(HOUR);

    let labels = labels("2026-03-08T00:30", "2026-03-08T04:30", step);

    assert_eq!(labels, "01:00 03:00 04:00");
}

#[test]
fn marks____clock_is_put_back____go_on_afterwards() {
    let step = Step::Micros(6 * HOUR);

    let labels = labels("2026-11-01T00:00", "2026-11-02T00:00", step);

    assert_eq!(labels, "Nov 1 06:00 12:00 18:00 Nov 2");
}

#[test]
fn range____same_day_or_not____repeats_only_what_is_needed() {
    let from = time("2026-12-30T13:00");

    let short = clock().range(from, from + HOUR);
    let long = clock().range(from, from + DAY);

    assert_eq!(short, "2026-12-30 13:00:00 – 14:00:00");
    assert_eq!(long, "2026-12-30 13:00:00 – 2026-12-31 13:00:00");
}

proptest! {
    #[test]
    fn marks____any_range____are_in_it_and_in_order(from: Time, length: Time, step in 0..STEPS.len()) {
        let to = from.saturating_add(length);

        let marks = clock().marks(from, to, STEPS[step]);

        prop_assert!(marks.len() <= MAX_MARKS);
        prop_assert!(marks.is_sorted_by(|a, b| a < b));
        prop_assert!(marks.iter().all(|mark| (from..=to).contains(mark)));
    }
}
