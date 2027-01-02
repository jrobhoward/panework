#![allow(non_snake_case)]

use rstest::rstest;

use super::*;
use crate::text::Indent;

/// The places where one movement after the other stops, as numbers in the text, from its start or from its end.
fn stops(content: &str, motion: Motion, from: Pos) -> String {
    let indent = Indent {
        width: 4,
        with_tabs: false,
    };
    let text = Text::new(content, indent);
    let mut pos = from;
    let mut places = Vec::new();
    while let Some(target) = motion.target(&text, pos, None) {
        if target == pos {
            break;
        }
        places.push(target);
        pos = target;
    }
    let mut lines = text.buffer().lines().to_vec();
    places.sort();
    for Pos { line, byte } in places.into_iter().rev() {
        lines[line].insert(byte, '|');
    }
    lines.join("\n")
}

#[rstest]
#[case("let x_1 = f(é);", "let |x_1 |= |f|(|é|);|")]
#[case("a\n\n  b c\n", "a\n|\n  |b |c\n|")]
fn word____small____stops_at_words_signs_and_empty_lines(#[case] text: &str, #[case] to: &str) {
    let motion = Motion::Word { is_big: false };

    assert_eq!(stops(text, motion, Pos::START), to);
}

#[test]
fn word____big____stops_only_after_spaces() {
    let motion = |is_big| Motion::Word { is_big };
    assert_eq!(stops("a.b c", motion(true), Pos::START), "a.b |c|");

    let motion = |is_big| Motion::WordBack { is_big };
    assert_eq!(stops("a.b c", motion(true), Pos::new(0, 5)), "|a.b |c");
    assert_eq!(stops("a.b c", motion(false), Pos::new(0, 5)), "|a|.|b |c");
}

#[rstest]
#[case("ab cd\n\n ef.\n", "a|b c|d\n\n e|f|.\n|")]
#[case("", "")]
fn word_end____each_word____stops_at_its_last_character(#[case] text: &str, #[case] to: &str) {
    let motion = Motion::WordEnd { is_big: false };

    assert_eq!(stops(text, motion, Pos::START), to);
}

#[test]
fn word_back____from_the_end____stops_at_the_starts_and_empty_lines() {
    let text = "ab cd\n\n  ef";

    let motion = Motion::WordBack { is_big: false };

    assert_eq!(stops(text, motion, Pos::new(2, 4)), "|ab |cd\n|\n  |ef");
}

#[test]
fn paragraph____each_way____stops_at_empty_lines_and_ends() {
    let text = "a\nb\n\n\nc\nd";
    let motion = |is_back| Motion::Paragraph { is_back };

    assert_eq!(stops(text, motion(false), Pos::START), "a\nb\n|\n\nc\nd|");
    assert_eq!(
        stops(text, motion(true), Pos::new(5, 1)),
        "|a\nb\n\n|\nc\nd"
    );
}

#[rstest]
#[case("|f(a[1], (b))", Some((0, 11)))]
#[case("f(a|[1], (b))", Some((0, 5)))]
#[case("f(a[1], (b)|)", Some((0, 1)))]
#[case("f({|\n  a }\n}) b", None)]
#[case("|{\n  (a) }\n b", Some((1, 6)))]
#[case("|(", None)]
fn bracket____each_place____leads_to_the_other_one(
    #[case] marked: &str,
    #[case] expected: Option<(usize, usize)>,
) {
    let (before, after) = marked.split_once('|').unwrap();
    let buffer = Buffer::new(&format!("{before}{after}"));

    let found = bracket(&buffer, Pos::new(0, before.len()));

    assert_eq!(found, expected.map(|(line, byte)| Pos::new(line, byte)));
}
