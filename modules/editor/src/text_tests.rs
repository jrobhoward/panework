#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

const USUAL: Indent = Indent {
    width: 4,
    with_tabs: false,
};

/// A text in which `|` is the cursor, and `[` the other end of the selection if there is one.
fn text(marked: &str) -> Text {
    let plain: String = marked.chars().filter(|c| !matches!(c, '|' | '[')).collect();
    let mut text = Text::new(&plain, USUAL);
    let place = |mark| {
        let before = marked.split_once(mark)?.0;
        let before: String = before.chars().filter(|c| !matches!(c, '|' | '[')).collect();
        let line = before.matches('\n').count();
        Some(Pos::new(
            line,
            before.len() - before.rfind('\n').map_or(0, |end| end + 1),
        ))
    };
    let cursor = place('|').unwrap();
    text.select(place('[').unwrap_or(cursor), cursor);
    text
}

fn marked(text: &Text) -> String {
    let (cursor, anchor) = (text.cursor, text.anchor);
    let mut marks = vec![(cursor, '|')];
    if anchor != cursor {
        marks.push((anchor, '['));
        marks.sort_by_key(|(pos, _)| *pos);
    }
    let mut lines = text.buffer().lines().to_vec();
    for (pos, mark) in marks.into_iter().rev() {
        lines[pos.line].insert(pos.byte, mark);
    }
    lines.join("\n")
}

#[rstest]
#[case::left("a|b", Step::Left, "|ab")]
#[case::left_over_a_line_end("a\n|b", Step::Left, "a|\nb")]
#[case::left_at_the_start("|a", Step::Left, "|a")]
#[case::right("|é!", Step::Right, "é|!")]
#[case::right_over_a_line_end("a|\nb", Step::Right, "a\n|b")]
#[case::word_right("|  let x_1 = 2;", Step::WordRight, "  let| x_1 = 2;")]
#[case::word_right_again("  let| x_1 = 2;", Step::WordRight, "  let x_1| = 2;")]
#[case::word_right_signs("a| += 2", Step::WordRight, "a +=| 2")]
#[case::word_left("  let x_1 |= 2;", Step::WordLeft, "  let |x_1 = 2;")]
#[case::word_left_over_a_line_end("a\n|b", Step::WordLeft, "a|\nb")]
#[case::up_at_the_top("ab|c", Step::Up(1), "|abc")]
#[case::down_at_the_bottom("a|bc", Step::Down(1), "abc|")]
#[case::down_over_tabs("abcde|f\n\tx", Step::Down(1), "abcdef\n\tx|")]
#[case::line_start("  ab|c", Step::LineStart, "  |abc")]
#[case::line_start_again("  |abc", Step::LineStart, "|  abc")]
#[case::line_end("a|bc\nd", Step::LineEnd, "abc|\nd")]
#[case::end("|a\nb", Step::End, "a\nb|")]
#[case::left_with_a_selection("a[bc|d", Step::Left, "a|bcd")]
#[case::right_with_a_selection("a|bc[d", Step::Right, "abc|d")]
fn go____each_step____leads_there(#[case] from: &str, #[case] step: Step, #[case] to: &str) {
    let mut text = text(from);

    text.go(step, false);

    assert_eq!(marked(&text), to);
}

#[test]
fn go____over_a_shorter_line____returns_to_the_column() {
    let mut text = text("abcd|e\n\nfghij");

    text.go(Step::Down(1), false);
    assert_eq!(marked(&text), "abcde\n|\nfghij");
    text.go(Step::Down(1), true);

    assert_eq!(marked(&text), "abcde\n[\nfghi|j");
}

#[rstest]
#[case::word("let na|me = 1", "let [name| = 1")]
#[case::end_of_a_word("name| ", "name[ |")]
#[case::end_of_the_line("name|", "[name|")]
#[case::empty_line("|", "|")]
fn word_at____each_place____is_the_word_there(#[case] from: &str, #[case] expected: &str) {
    let mut text = text(from);

    let Range { start, end } = text.word_at(text.cursor());
    text.select(start, end);

    assert_eq!(marked(&text), expected);
}

#[test]
fn undo____after_typing____takes_back_word_by_word() {
    let mut text = text("|");
    for typed in ["o", "n", "e", " ", "t", "w", "o"] {
        text.type_text(typed);
    }

    assert!(text.undo().is_some());
    assert_eq!(marked(&text), "one |");
    assert!(text.undo().is_some());
    assert_eq!(marked(&text), "|");
    assert!(text.undo().is_none());
    assert_eq!([0; 3].map(|_| text.redo().is_some()), [true, true, false]);

    assert_eq!(marked(&text), "one two|");
}

#[test]
fn undo____after_deleting____brings_all_back_at_once() {
    let mut text = text("a b|c");
    text.type_text("x");
    for _ in 0..3 {
        text.delete(Step::Left);
    }
    assert_eq!(marked(&text), "a|c");

    text.undo();
    assert_eq!(marked(&text), "a bx|c");
    text.undo();

    assert_eq!(marked(&text), "a b|c");
}

#[test]
fn undo____grouped_changes____go_together() {
    let mut text = text("|");
    text.group(true);
    text.type_text("a b");
    text.new_line();
    text.set_cursor(Pos::START);
    text.type_text("c");
    text.group(false);
    text.type_text("d");

    text.undo();
    assert_eq!(marked(&text), "c|a b\n");
    text.undo();

    assert_eq!(marked(&text), "|");
}

#[rstest]
#[case::like_the_line_before("\tab|c", "\tab\n\t|c")]
#[case::within_the_indentation("  |  a", "  \n  |  a")]
#[case::with_a_selection("  a[b\nc|d", "  a\n  |d")]
fn new_line____each_place____keeps_the_indentation(#[case] from: &str, #[case] expected: &str) {
    let mut text = text(from);

    text.new_line();

    assert_eq!(marked(&text), expected);
}

#[rstest]
#[case::to_the_next_column("ab|", "ab  |")]
#[case::as_in_the_text("\tx\nab|", "\tx\nab\t|")]
#[case::lines("a[b\n\n  c|d\ne", "    a[b\n\n      c|d\ne")]
#[case::not_the_line_after("[a\nb\n|c", "[    a\n    b\n|c")]
fn indent____each_selection____is_moved_to_the_right(#[case] from: &str, #[case] expected: &str) {
    let mut text = text(from);

    text.indent();

    assert_eq!(marked(&text), expected);
    text.undo();
    assert_eq!(text.buffer().text(), from.replace(['|', '['], ""));
}

#[rstest]
#[case::one_line("      a|b", "  a|b")]
#[case::less_than_a_level("  a|b", "a|b")]
#[case::tab("\t\ta|", "\ta|")]
#[case::lines("    [a\n b|\nc", "[a\nb|\nc")]
#[case::nothing_to_take("a|", "a|")]
fn unindent____each_line____loses_one_level(#[case] from: &str, #[case] expected: &str) {
    let mut text = text(from);

    text.unindent();

    assert_eq!(marked(&text), expected);
}

#[test]
fn backspace____in_spaces_that_indent____goes_back_by_one_level() {
    let mut text = text("          |a  b");

    text.backspace();
    assert_eq!(text.buffer().text(), "        a  b");
    text.backspace();
    assert_eq!(text.buffer().text(), "    a  b");
    // These spaces are within the text.
    text.set_cursor(Pos::new(0, 7));
    text.backspace();

    assert_eq!(text.buffer().text(), "    a b");
}

#[test]
fn delete_around____more_than_there_is____stays_in_the_line() {
    let mut text = text("x\naé|b\ny");

    text.delete_around(1, 9);

    assert_eq!(text.buffer().text(), "x\na\ny");
    assert_eq!(text.cursor(), Pos::new(1, 1));
}

#[test]
fn reload____other_text____keeps_the_line_and_can_be_taken_back() {
    let mut text = text("a\nbc|d\ne");
    text.type_text("x");

    text.reload("new\na\nbcd\n");
    assert_eq!(marked(&text), "new\na|\nbcd\n");
    assert!(!text.buffer().is_modified());
    text.undo();

    assert_eq!(text.buffer().text(), "a\nbcxd\ne");
    assert!(text.buffer().is_modified());
}
