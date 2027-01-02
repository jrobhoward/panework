#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

#[rstest]
#[case("")]
#[case("2")]
#[case("20d")]
#[case("d2")]
#[case("g")]
#[case("dg")]
#[case("f")]
#[case("dt")]
#[case("r")]
fn parse____not_complete____waits_for_more(#[case] typed: &str) {
    assert_eq!(parse(typed), Err(Stop::More));
}

#[rstest]
#[case("Q")]
#[case("dc")]
#[case("gx")]
#[case("dx")]
fn parse____no_command____means_nothing(#[case] typed: &str) {
    assert_eq!(parse(typed), Err(Stop::Nothing));
}

#[rstest]
#[case("j", None)]
#[case("0", None)]
#[case("12j", Some(12))]
#[case("10j", Some(10))]
#[case("2d3j", Some(6))]
#[case("d3j", Some(3))]
#[case("99999999999999999999999j", Some(MAX_COUNT))]
#[case("99999999999d99999999999j", Some(MAX_COUNT))]
fn parse____number____counts(#[case] typed: &str, #[case] expected: Option<usize>) {
    assert_eq!(parse(typed).unwrap().count, expected);
}

#[test]
fn parse____short_command____is_the_same_as_the_long_one() {
    let pairs = [
        ("x", "dl"),
        ("X", "dh"),
        ("D", "d$"),
        ("3C", "3c$"),
        ("s", "cl"),
        ("2S", "2cc"),
        ("Y", "yy"),
    ];

    for (short, long) in pairs {
        assert_eq!(parse(short), parse(long), "{short}");
    }
}

proptest! {
    #[test]
    fn parse____anything____ends(typed in any::<String>()) {
        if let Ok(Counted { count, .. }) = parse(&typed) {
            prop_assert!(count != Some(0));
        }
    }
}
