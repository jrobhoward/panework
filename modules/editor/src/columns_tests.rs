#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

#[rstest]
#[case::plain("abc", 2, 2)]
#[case::end("abc", 3, 3)]
#[case::tab_at_the_start("\tb", 1, 4)]
#[case::tab_after_text("ab\tc", 3, 4)]
#[case::letters_of_two_bytes("éé!", 4, 2)]
#[case::wide("日本x", 6, 4)]
#[case::two_chars_in_one("e\u{301}x", 3, 1)]
#[case::control_character("a\u{1b}b", 2, 2)]
fn column_of____each_kind_of_character____is_where_it_is_drawn(
    #[case] line: &str,
    #[case] byte: usize,
    #[case] column: usize,
) {
    assert_eq!(column_of(line, byte, 4), column);
    assert_eq!(byte_at(line, column, 4), byte);
}

#[test]
fn byte_at____within_a_character____is_its_start() {
    assert_eq!(byte_at("a\tb", 2, 4), 1);
    assert_eq!(byte_at("日本", 3, 4), 3);
    assert_eq!(byte_at("ab", 9, 4), 2);
}

#[test]
fn next_and_previous____two_chars_in_one____are_passed_together() {
    let line = "ae\u{301}b";

    assert_eq!(next(line, 1), 4);
    assert_eq!(previous(line, 4), 1);
    assert_eq!(next(line, 5), 5);
    assert_eq!(previous(line, 0), 0);
}
