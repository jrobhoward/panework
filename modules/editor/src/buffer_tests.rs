#![allow(non_snake_case)]

use proptest::collection::vec;
use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn at(line: usize, byte: usize) -> Pos {
    Pos::new(line, byte)
}

#[rstest]
#[case::within_a_line(at(0, 1)..at(0, 3), "XY", "aXYd\nefgh\nij", at(0, 3))]
#[case::new_lines(at(1, 2)..at(1, 2), "1\n2\n3", "abcd\nef1\n2\n3gh\nij", at(3, 1))]
#[case::over_lines(at(0, 2)..at(2, 1), "", "abj", at(0, 2))]
#[case::over_lines_with_text(at(0, 2)..at(2, 1), "-\n-", "ab-\n-j", at(1, 1))]
#[case::a_whole_line(at(1, 0)..at(2, 0), "", "abcd\nij", at(1, 0))]
#[case::at_the_end(at(2, 2)..at(2, 2), "\n", "abcd\nefgh\nij\n", at(3, 0))]
#[case::beyond_the_end(at(7, 9)..at(8, 0), "k", "abcd\nefgh\nijk", at(2, 3))]
fn replace____each_place____gives_the_text_and_its_end(
    #[case] range: Range<Pos>,
    #[case] text: &str,
    #[case] expected: &str,
    #[case] end: Pos,
) {
    let mut buffer = Buffer::new("abcd\nefgh\nij");

    assert_eq!(buffer.replace(range, text), end);

    assert_eq!(buffer.text(), expected);
    buffer.undo();
    assert_eq!(buffer.text(), "abcd\nefgh\nij");
}

#[test]
fn replace____within_a_character____begins_before_it() {
    let mut buffer = Buffer::new("aé");

    buffer.replace(at(0, 2)..at(0, 3), "");

    assert_eq!(buffer.text(), "a");
}

#[test]
fn undo____changes_of_one_step____go_together() {
    let mut buffer = Buffer::new("");
    buffer.replace(at(0, 0)..at(0, 0), "a");
    buffer.replace(at(0, 1)..at(0, 1), "b");
    buffer.end_step();
    buffer.replace(at(0, 2)..at(0, 2), "c");

    assert_eq!(buffer.undo(), Some(at(0, 2)..at(0, 2)));
    assert_eq!(buffer.text(), "ab");
    buffer.undo();
    assert_eq!(buffer.text(), "");
    assert_eq!(buffer.undo(), None);
    assert_eq!(buffer.redo(), Some(at(0, 0)..at(0, 2)));
    assert_eq!(buffer.text(), "ab");
    // Another change is the end of what could be done again.
    buffer.replace(at(0, 0)..at(0, 0), "x");
    assert_eq!(buffer.redo(), None);
}

#[test]
fn is_modified____back_at_what_was_saved____is_false_again() {
    let mut buffer = Buffer::new("");
    buffer.replace(at(0, 0)..at(0, 0), "a");
    assert!(buffer.is_modified());

    buffer.set_saved();
    assert!(!buffer.is_modified());
    // Not one step with the change before.
    buffer.replace(at(0, 1)..at(0, 1), "b");
    assert!(buffer.is_modified());
    buffer.undo();
    assert!(!buffer.is_modified());
    buffer.undo();
    assert!(buffer.is_modified());
    buffer.replace(at(0, 0)..at(0, 0), "c");

    // As many steps as when it was saved, but another text.
    assert!(buffer.is_modified());
}

#[test]
fn take_changed____several_changes____is_the_first_line() {
    let mut buffer = Buffer::new("a\nb\nc");
    assert_eq!(buffer.take_changed(), Some(0));
    assert_eq!(buffer.take_changed(), None);

    buffer.replace(at(2, 0)..at(2, 0), "x");
    buffer.replace(at(1, 0)..at(1, 0), "x");
    buffer.replace(at(2, 0)..at(2, 0), "x");

    assert_eq!(buffer.take_changed(), Some(1));
}

proptest! {
    /// The same changes to a `String` are the model.
    #[test]
    fn replace____any_changes____are_the_same_as_in_a_string(
        text in "[aé\n]{0,20}",
        changes in vec((0..25usize, 0..25usize, "[bü\n]{0,4}", any::<bool>()), 0..12),
    ) {
        let mut buffer = Buffer::new(&text);
        let mut model = text.clone();
        let pos = |text: &str, chars: usize| {
            let before: String = text.chars().take(chars).collect();
            (before.len(), end_of(Pos::START, &before))
        };
        for (a, b, new, ends) in changes {
            let (from, start) = pos(&model, a.min(b));
            let (to, end) = pos(&model, a.max(b));
            prop_assert_eq!(buffer.slice(start..end), &model[from..to]);
            let new_end = buffer.replace(start..end, &new);
            model.replace_range(from..to, &new);
            prop_assert_eq!(buffer.text(), &*model);
            prop_assert_eq!(new_end, end_of(start, &new));
            if ends {
                buffer.end_step();
            }
        }

        while buffer.undo().is_some() {}
        prop_assert_eq!(buffer.text(), &*text);
        prop_assert!(!buffer.is_modified());
        while buffer.redo().is_some() {}
        prop_assert_eq!(buffer.text(), model);
    }
}
