#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

const HOUR: Time = 3600 * SECOND;
const NOW: Time = 1_000_000 * SECOND;

/// The range was moved to `NOW` the last time. One of 1200 points in an hour is 3 seconds.
#[rstest]
#[case::too_early(SECOND, 1200, false, 2 * SECOND)]
#[case::time_for_it(3 * SECOND, 1200, true, 3 * SECOND)]
#[case::many_points(SECOND, 50_000, true, SECOND)]
#[case::one_point(4 * SECOND, 1, false, SECOND)]
#[case::clock_set_back(-HOUR, 1200, true, 3 * SECOND)]
fn follow____after_a_while____moves_by_whole_steps(
    #[case] later: Time,
    #[case] points: u32,
    #[case] is_moved: bool,
    #[case] wait: Time,
) {
    let now = NOW + later;

    let followed = follow(NOW - HOUR, NOW, now, points);

    assert_eq!(followed.range, is_moved.then_some((now - HOUR, now)));
    assert_eq!(followed.wait, wait);
}

proptest! {
    #[test]
    fn follow____possible_range____keeps_its_length(
        from in -NOW..NOW, length in 1..NOW, now in 0..2 * NOW, points in any::<u32>(),
    ) {
        let followed = follow(from, from + length, now, points);

        if let Some((start, end)) = followed.range {
            prop_assert_eq!((start, end), (now - length, now));
        }
    }

    #[test]
    fn follow____anything____does_not_panic_or_wait_for_long(
        from in any::<Time>(), to in any::<Time>(), now in any::<Time>(), points in any::<u32>(),
    ) {
        let followed = follow(from, to, now, points);

        prop_assert!((1..=LONGEST_STEP).contains(&followed.wait));
    }
}
