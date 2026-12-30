#![allow(non_snake_case)]

use super::*;

const FAST: Duration = Duration::from_millis(1);
const SLOW: Duration = Duration::from_millis(20);

fn times(frames: &[(usize, Duration)]) -> FrameTimes {
    let mut times = FrameTimes::default();
    for (count, time) in frames {
        for _ in 0..*count {
            times.add(*time);
        }
    }
    times
}

#[test]
fn upper_quarter____few_frames____is_unknown() {
    assert_eq!(times(&[(15, SLOW)]).upper_quarter(), None);
    assert_eq!(times(&[(16, SLOW)]).upper_quarter(), Some(SLOW));
}

#[test]
fn upper_quarter____some_slow____counts_from_one_in_four() {
    assert_eq!(times(&[(15, SLOW), (49, FAST)]).upper_quarter(), Some(FAST));
    assert_eq!(times(&[(16, SLOW), (48, FAST)]).upper_quarter(), Some(SLOW));
}

#[test]
fn upper_quarter____slow_long_ago____is_forgotten() {
    let times = times(&[(1000, SLOW), (64, FAST)]);

    assert_eq!(times.upper_quarter(), Some(FAST));
    assert_eq!(times.last.len(), 64);
}
