#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

#[rstest]
#[case(0.0, "0")]
#[case(-0.000_01, "0")]
#[case(82.1, "82.1")]
#[case(-0.012_345, "-0.0123")]
#[case(1450.26, "1450.3")]
#[case(123_456.7, "123457")]
#[case(100.0, "100")]
#[case(f64::INFINITY, "inf")]
fn number____value____has_five_digits_at_most(#[case] value: f64, #[case] expected: &str) {
    assert_eq!(number(value), expected);
}
