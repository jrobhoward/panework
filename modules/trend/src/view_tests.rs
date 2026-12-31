#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

#[rstest]
#[case::whole_numbers((-2.0, 11.0), 100.0, &[0.0, 5.0, 10.0])]
#[case::fractions((5.95, 6.35), 120.0, &[6.0, 6.1, 6.2, 6.3])]
#[case::large_numbers((1380.0, 1520.0), 80.0, &[1400.0, 1450.0, 1500.0])]
#[case::not_at_the_edge((0.0, 10.0), 100.0, &[5.0])]
#[case::no_space((0.0, 1.0), 0.0, &[])]
#[case::impossible((0.0, f64::INFINITY), 100.0, &[])]
fn value_marks____range____are_round(
    #[case] (low, high): (f64, f64),
    #[case] height: f32,
    #[case] expected: &[f64],
) {
    let marks = value_marks(low, high, height);

    assert_eq!(marks.len(), expected.len(), "{marks:?}");
    for (mark, expected) in marks.iter().zip(expected) {
        assert!((mark.value - expected).abs() < 1e-9, "{marks:?}");
    }
}

#[rstest]
#[case(79.5, 0.5, "79.5")]
#[case(6.100_000_000_000_000_5, 0.1, "6.1")]
#[case(-0.000_000_1, 20.0, "0")]
#[case(1400.0, 50.0, "1400")]
#[case(0.002, 0.002, "0.002")]
fn mark_text____value____has_the_decimals_of_the_step(
    #[case] value: f64,
    #[case] step_size: f64,
    #[case] expected: &str,
) {
    assert_eq!(mark_text(GridMark { value, step_size }), expected);
}

#[rstest]
#[case("Line 1/Pump A/Speed", 30, "Line 1/Pump A/Speed")]
#[case("Line 1/Pump A/Speed", 15, "…/Pump A/Speed")]
#[case("Line 1/Pump A/Speed", 3, "…/Speed")]
#[case("Speed", 3, "Speed")]
fn shorten____name____keeps_the_end(
    #[case] name: &str,
    #[case] space: usize,
    #[case] expected: &str,
) {
    let short = shorten(name, |text| text.chars().count() <= space);

    assert_eq!(short, expected);
}

#[rstest]
#[case::nothing(&[], (-0.05, 1.05))]
#[case::several(&[(0.0, 10.0), (5.0, 20.0)], (-1.0, 21.0))]
#[case::all_the_same(&[(0.0, 0.0)], (-0.05, 0.05))]
#[case::large(&[(1000.0, 1000.0)], (950.0, 1050.0))]
fn scale____values____has_space_around_them(
    #[case] extremes: &[(f64, f64)],
    #[case] expected: (f64, f64),
) {
    assert_eq!(scale(extremes.iter().copied()), expected);
}

/// A database can hold anything, and the axis must have an end all the same.
#[rstest]
#[case::everything(f64::MIN, f64::MAX)]
#[case::largest(f64::MAX, f64::MAX)]
#[case::smallest(5e-324, 5e-324)]
fn scale____extreme_values____has_two_ends(#[case] low: f64, #[case] high: f64) {
    let (from, to) = scale([(low, high)].into_iter());

    assert!(
        from.is_finite() && to.is_finite() && from < to,
        "{from} {to}"
    );
    assert!((to - from).is_finite());
}

proptest! {
    #[test]
    fn value_marks____any_values____are_few_and_in_the_plot(a: f64, b: f64, height in 1.0..4000.0_f32) {
        prop_assume!(a.is_finite() && b.is_finite());
        let (from, to) = scale([(a.min(b), a.max(b))].into_iter());

        let marks = value_marks(from, to, height);

        prop_assert!(from < to);
        prop_assert!(marks.len() <= 256);
        prop_assert!(marks.iter().all(|mark| (from..=to).contains(&mark.value)));
    }
}
