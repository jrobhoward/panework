#![allow(non_snake_case)]

use super::*;

fn encode(time: Time) -> BytesMut {
    let mut out = BytesMut::new();
    Stamp(time).to_sql(&Type::TIMESTAMPTZ, &mut out).unwrap();
    out
}

#[test]
fn from_sql____any_time____is_what_was_sent() {
    for time in [0, -1, ORIGIN, 1_800_000_000 * SECOND + 1] {
        let stamp = Stamp::from_sql(&Type::TIMESTAMPTZ, &encode(time)).unwrap();

        assert_eq!(stamp, Stamp(time));
    }
}

#[test]
fn from_sql____infinity_or_garbage____does_not_panic() {
    let infinity = Stamp::from_sql(&Type::TIMESTAMPTZ, &i64::MAX.to_be_bytes()).unwrap();

    assert_eq!(infinity, Stamp(i64::MAX));
    assert!(Stamp::from_sql(&Type::TIMESTAMPTZ, b"abc").is_err());
}
