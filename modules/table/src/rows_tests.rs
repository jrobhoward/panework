#![allow(non_snake_case)]

use historian_data::SECOND;
use rstest::rstest;

use super::*;

const GAP: (f64, f64) = (f64::NAN, f64::NAN);

fn zone() -> TimeZone {
    TimeZone::posix("CST6CDT,M3.2.0,M11.1.0").unwrap()
}

fn series(unit: &str, is_reduced: bool, values: &[(Time, (f64, f64))]) -> Option<Series> {
    Some(Series {
        unit: unit.to_owned(),
        is_reduced,
        times: values.iter().map(|(time, _)| time * SECOND).collect(),
        low: values.iter().map(|(_, (low, _))| *low).collect(),
        high: values.iter().map(|(_, (_, high))| *high).collect(),
    })
}

/// From 10 to 20 seconds.
fn rows(tags: &[&str], series: Vec<Option<Series>>) -> Option<Rows> {
    let request = ValuesRequest {
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        from: 10 * SECOND,
        to: 20 * SECOND,
        points: 100,
    };
    Rows::new(&request, Values { series })
}

#[test]
fn new____different_times____has_a_row_for_each() {
    let a = series(
        "bar",
        false,
        &[(9, (0.0, 0.0)), (10, (1.0, 1.0)), (12, GAP)],
    );
    let b = series("rpm", true, &[(12, (3.0, 4.0)), (20, (5.0, 5.0))]);

    let rows = rows(&["a", "b", "gone"], vec![a, b, None]).unwrap();

    // Without the values before and after the range.
    assert_eq!(
        (rows.time(0), rows.time(1)),
        (Some(10 * SECOND), Some(12 * SECOND))
    );
    assert_eq!(rows.count(), 2);
    let cells = rows
        .columns
        .iter()
        .map(|column| [10, 12].map(|time| column.at(time * SECOND)));
    let expected = [
        [Cell::Value(1.0), Cell::Gap],
        [Cell::Empty, Cell::Range(3.0, 4.0)],
        [Cell::Empty, Cell::Empty],
    ];
    assert_eq!(cells.collect::<Vec<_>>(), expected);
}

#[test]
fn new____answer_does_not_fit____is_refused() {
    assert!(rows(&["a", "b"], vec![None]).is_none());
}

#[test]
fn csv____values____are_complete_and_quoted() {
    let a = series("bar", false, &[(10, (1.5, 1.5)), (12, GAP)]);
    let b = series("", true, &[(12, (-3.0, 0.125)), (13, (2.0, 2.0))]);

    let rows = rows(&["a \"1\", x", "b", "gone"], vec![a, b, None]).unwrap();

    let expected = "time,UTC offset,\"a \"\"1\"\", x (bar)\",b lowest,b highest,gone\r\n\
        1969-12-31T18:00:10,-06:00,1.5,,,\r\n\
        1969-12-31T18:00:12,-06:00,,-3,0.125,\r\n\
        1969-12-31T18:00:13,-06:00,,2,2,\r\n";
    assert_eq!(rows.csv(&zone()), expected);
}

#[test]
fn time_and_offset____clock_is_put_back____is_clear() {
    // The first of November 2026, 01:30 in summer time, and an hour later.
    let before = 1_793_514_600 * SECOND;

    let texts = [before, before + 3600 * SECOND].map(|time| time_and_offset(time + 1000, &zone()));

    assert_eq!(
        texts,
        [
            "2026-11-01T01:30:00.001,-05:00",
            "2026-11-01T01:30:00.001,-06:00"
        ]
    );
}

#[rstest]
#[case::whole_seconds(&[10_546_399, 12_000_000, 13_000_000], "1970-01-01 00:00:10")]
#[case::closer(&[10_546_399, 12_000_000, 12_500_000], "1970-01-01 00:00:10.546399")]
#[case::only_one(&[10_546_399], "1970-01-01 00:00:10")]
fn time_text____distance_of_rows____decides_about_fractions(
    #[case] times: &[Time],
    #[case] expected: &str,
) {
    let series = Series {
        times: times.to_vec(),
        low: vec![1.0; times.len()],
        high: vec![1.0; times.len()],
        ..Series::default()
    };

    let rows = rows(&["a"], vec![Some(series)]).unwrap();

    assert_eq!(rows.time_text(0, &TimeZone::UTC).as_deref(), Some(expected));
    assert_eq!(rows.time_text(times.len(), &TimeZone::UTC), None);
}
