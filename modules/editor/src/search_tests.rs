#![allow(non_snake_case)]
// A list with one match is meant.
#![allow(clippy::single_range_in_vec_init)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn at(line: usize, byte: usize) -> Pos {
    Pos::new(line, byte)
}

#[rstest]
#[case::any_case("ab", "AB ab aB", &[0..2, 3..5, 6..8])]
#[case::capital_letter("Ab", "AB Ab ab", &[3..5])]
#[case::no_overlap("aa", "aaaaa", &[0..2, 2..4])]
#[case::other_letters("é", "aÉé", &[1..3, 3..5])]
#[case::at_the_end("b", "ab", &[1..2])]
#[case::longer_than_the_line("abc", "ab", &[])]
fn in_line____each_text____has_these_matches(
    #[case] wanted: &str,
    #[case] line: &str,
    #[case] expected: &[Range<usize>],
) {
    let search = Search::new(wanted).unwrap();

    let found: Vec<_> = search.in_line(line).collect();

    assert_eq!(found, expected);
}

#[test]
fn new____nothing____is_none() {
    assert_eq!(Search::new(""), None);
}

#[rstest]
#[case::here(at(0, 0), at(0, 0), at(2, 2))]
#[case::behind_the_first(at(0, 1), at(0, 3), at(0, 0))]
#[case::in_another_line(at(0, 4), at(2, 2), at(0, 3))]
#[case::over_the_end(at(2, 3), at(0, 0), at(2, 2))]
fn next_and_previous____from_each_place____go_around(
    #[case] from: Pos,
    #[case] next: Pos,
    #[case] previous: Pos,
) {
    let buffer = Buffer::new("x  x\n\nabx");
    let search = Search::new("x").unwrap();

    assert_eq!(search.next(&buffer, from).unwrap().start, next);
    assert_eq!(search.previous(&buffer, from).unwrap().start, previous);
}

#[test]
fn next____no_match____is_none() {
    let buffer = Buffer::new("a\nb");
    let search = Search::new("x").unwrap();

    assert_eq!(search.next(&buffer, at(1, 0)), None);
    assert_eq!(search.previous(&buffer, at(1, 0)), None);
}

proptest! {
    #[test]
    fn in_line____any_text____is_within_the_line(line in ".{0,20}", wanted in ".{1,3}") {
        let search = Search::new(&wanted).unwrap();

        for found in search.in_line(&line) {
            prop_assert!(line.get(found).is_some_and(|text| !text.is_empty()));
        }
    }
}

#[test]
fn word____in_a_text____finds_only_whole_ones() {
    let search = Search::word("ab").unwrap();

    let found: Vec<_> = search.in_line("ab abc x_ab Ab (ab)").collect();

    assert_eq!(found, [0..2, 16..18]);
}
