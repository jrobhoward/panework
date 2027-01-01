#![allow(non_snake_case)]

use historian_data::SECOND;
use rstest::rstest;

use super::*;
use crate::time::time_tests::utc;

const HOUR: Time = 3600 * SECOND;

/// A chart from 01:00 to 02:00 in UTC, on the first day of 1970.
fn chart() -> Chart {
    let mut chart = Chart::new(2 * HOUR);
    chart.set_range(HOUR, 2 * HOUR);
    chart
}

fn typed(from: Option<&str>, to: Option<&str>) -> Properties {
    Properties {
        from: from.map(str::to_owned),
        to: to.map(str::to_owned),
        problem: None,
    }
}

#[rstest]
#[case::only_start(Some("1970-01-01 01:30"), None, HOUR * 3 / 2, 2 * HOUR)]
#[case::only_end(None, Some("03:00"), HOUR, 3 * HOUR)]
#[case::both_later(Some("05:00"), Some("06:00"), 5 * HOUR, 6 * HOUR)]
#[case::only_dates(Some("1970-01-02"), Some("1970-01-03"), 24 * HOUR, 48 * HOUR)]
#[case::spaces(Some("  01:30 "), None, HOUR * 3 / 2, 2 * HOUR)]
fn finish____possible____is_shown(
    #[case] from: Option<&str>,
    #[case] to: Option<&str>,
    #[case] expected_from: Time,
    #[case] expected_to: Time,
) {
    let mut chart = chart();
    chart.set_follows(true, 2 * HOUR);
    let mut properties = typed(from, to);

    assert!(properties.finish(&mut chart, &utc()));

    let setup = chart.setup();
    assert_eq!((setup.from, setup.to), (expected_from, expected_to));
    assert!(!setup.follows);
    assert!(properties.from.is_none() && properties.to.is_none());
}

#[rstest]
#[case::no_time(Some("yesterday"), None, "A time looks like")]
#[case::empty(None, Some(""), "A time looks like")]
#[case::no_such_day(Some("1970-02-30 10:00"), None, "A time looks like")]
#[case::start_after_end(Some("05:00"), None, "The start has to be before the end.")]
#[case::nothing_between(Some("02:00"), None, "The start has to be before the end.")]
#[case::too_early(Some("1969-12-31 23:00"), None, "from 1970 to 2286")]
#[case::too_late(None, Some("2300-01-01"), "from 1970 to 2286")]
fn finish____not_possible____says_why_and_keeps_it(
    #[case] from: Option<&str>,
    #[case] to: Option<&str>,
    #[case] expected: &str,
) {
    let mut chart = chart();
    let mut properties = typed(from, to);

    assert!(!properties.finish(&mut chart, &utc()));

    assert!(properties.problem.unwrap().contains(expected));
    assert_eq!(properties.from.as_deref(), from);
    assert_eq!(chart.setup().from, HOUR);
}
