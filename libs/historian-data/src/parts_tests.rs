#![allow(non_snake_case)]

use super::*;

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

#[test]
fn start____times_in_a_range____is_a_round_time_or_the_start_of_the_range() {
    let parts = Parts::new(7, 107, 11);

    assert_eq!(parts.step(), Some(20));
    let starts = [7, 19, 20, 39, 40, 106].map(|time| parts.start(time));
    assert_eq!(starts, [7, 7, 20, 20, 40, 100]);
}

#[test]
fn start____only_one_point____is_the_start_of_the_range() {
    let parts = Parts::new(-7, 107, 1);

    assert_eq!(parts.step(), None);
    assert_eq!(parts.start(100), -7);
}
