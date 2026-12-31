#![allow(non_snake_case)]

use super::*;

#[test]
fn shorten____long_or_with_line_breaks____fits_on_one_line() {
    assert_eq!(shorten("a\nb\u{7}"), "ab");
    assert_eq!(shorten(&"é".repeat(61)), format!("{}…", "é".repeat(60)));
    assert_eq!(shorten(&"é".repeat(60)), "é".repeat(60));
}

#[test]
fn lines____several____are_kept_but_cut() {
    assert_eq!(lines("a\nb\u{7}", 3), "a\nb");
    assert_eq!(lines("a\nbc", 3), "a\nb…");
}
