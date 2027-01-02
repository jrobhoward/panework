//! The panels, without the shell.
#![allow(non_snake_case)]

use panework::egui::{Key, Modifiers, vec2};
use panework::testing::{DialogChoice, DialogContent, Harness};
use rstest::rstest;
use tempfile::TempDir;

use super::*;

const FIRST: &str = "editor.text#1";
const SECOND: &str = "editor.text#2";

fn harness() -> Harness<Editor> {
    Harness::new(include_str!("../module.json"))
}

/// A file with this text in a directory of its own.
fn file(name: &str, text: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    fs::write(&path, text).unwrap();
    (dir, path)
}

/// The panels with files.
fn open(test: &mut Harness<Editor>) -> Vec<String> {
    let state: State = serde_json::from_slice(&test.save()).unwrap();
    state.open.into_keys().collect()
}

#[test]
fn open_file____edited_and_saved____has_the_new_text() {
    let (_dir, path) = file("a.txt", "one\r\ntwo\r\n");
    let mut test = harness();

    test.open_file(&path).unwrap();
    let mut panel = test.panel(FIRST);
    assert!(panel.shows("one") && panel.shows("3") && panel.shows("CRLF"));
    assert_eq!(
        (panel.title(), panel.is_modified()),
        ("a.txt".to_owned(), false)
    );
    // It can be typed into at once.
    panel.type_text("x");
    panel.press_key(Key::End, Modifiers::COMMAND);
    panel.type_text("é");
    assert!(panel.shows("xone") && panel.shows("Line 3, column 2"));
    assert!(panel.is_modified());
    panel.save().unwrap();

    assert!(!test.panel(FIRST).is_modified());
    assert_eq!(fs::read_to_string(&path).unwrap(), "xone\r\ntwo\r\né");
}

#[test]
fn open_file____is_open_already____shows_the_same_panel() {
    let (dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).type_text("x");

    test.open_file(dir.path().join(".").join("a.txt")).unwrap();

    assert!(test.panel(FIRST).shows("xone"));
    assert_eq!(open(&mut test), [FIRST]);
}

#[test]
fn open_file____no_text____says_why() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a.bin");
    fs::write(&path, [0, 159, 146, 150]).unwrap();
    let mut test = harness();

    let error = test.open_file(&path).unwrap_err();

    assert_eq!(error.to_string(), "it is not a text in UTF-8");
    assert!(open(&mut test).is_empty());
}

#[test]
fn titles____same_name____have_the_directory_too() {
    let (dir, first) = file("a.txt", "");
    let second = dir.path().join("sub").join("a.txt");
    fs::create_dir(second.parent().unwrap()).unwrap();
    fs::write(&second, "").unwrap();
    let mut test = harness();

    test.open_file(&first).unwrap();
    test.open_file(&second).unwrap();

    assert_eq!(test.panel(SECOND).title(), "a.txt (sub)");
    assert!(test.panel(FIRST).title().starts_with("a.txt ("));
    test.panel(SECOND).close();
    assert_eq!(test.panel(FIRST).title(), "a.txt");
}

#[test]
fn new____saved____asks_for_a_place_first() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("b.txt");
    let mut test = harness();
    test.command("editor.new");
    let mut panel = test.panel(FIRST);
    assert_eq!(
        (panel.title(), panel.is_modified()),
        ("New text".to_owned(), false)
    );
    panel.type_text("one");

    panel.save().unwrap();
    // Nothing is saved yet.
    assert!(panel.is_modified());
    test.answer_dialog(DialogChoice::Nothing);
    assert!(test.panel(FIRST).is_modified());
    test.panel(FIRST).save().unwrap();
    let dialog = test.dialog().unwrap();
    let DialogContent::SaveFile { file_name, .. } = &dialog.content else {
        panic!("{dialog:?} should be about saving a file");
    };
    assert_eq!(file_name, "New text.txt");
    test.answer_dialog(DialogChoice::File(path.clone()));

    let panel = test.panel(FIRST);
    assert_eq!(
        (panel.title(), panel.is_modified()),
        ("b.txt".to_owned(), false)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
}

#[test]
fn save_as____other_place____leaves_the_first_file_as_it_was() {
    let (dir, path) = file("a.txt", "one");
    let other = dir.path().join("b.txt");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).type_text("x");

    let mut panel = test.panel(FIRST);
    panel.standard_command(StandardCommand::SaveAs);
    test.answer_dialog(DialogChoice::File(other.clone()));
    let mut panel = test.panel(FIRST);
    assert_eq!(
        (panel.title(), panel.is_modified()),
        ("b.txt".to_owned(), false)
    );
    panel.type_text("y");
    panel.save().unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
    assert_eq!(fs::read_to_string(&other).unwrap(), "xyone");
}

#[test]
fn save____not_possible____says_why_and_keeps_the_changes() {
    let (dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).type_text("x");
    drop(dir);

    let error = test.panel(FIRST).save().unwrap_err();

    assert!(!error.to_string().is_empty());
    assert!(test.panel(FIRST).is_modified());
}

#[rstest]
#[case::replaced(DialogChoice::Button(0), "xone")]
#[case::cancelled(DialogChoice::Button(1), "other program")]
#[case::closed(DialogChoice::Nothing, "other program")]
fn save____another_program_wrote_the_file____asks_first(
    #[case] choice: DialogChoice,
    #[case] expected: &str,
) {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).type_text("x");
    fs::write(&path, "other program").unwrap();

    test.panel(FIRST).save().unwrap();
    test.panel(FIRST).save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "other program");
    test.answer_dialog(choice);

    assert!(test.dialog().is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert_eq!(test.panel(FIRST).is_modified(), expected != "xone");
}

/// Replaces a file at once, as other programs do. The time of the last change could be the same as before, so the text has to
/// have another length.
fn replace(path: &Path, text: &str) {
    let other = path.with_extension("new");
    fs::write(&other, text).unwrap();
    fs::rename(&other, path).unwrap();
}

#[test]
fn another_program____changes_the_file____shows_the_new_text() {
    let (_dir, path) = file("a.txt", "one\ntwo");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).press_key(Key::ArrowDown, Modifiers::NONE);

    replace(&path, "one\nother");
    test.wait_until(|test| test.panel(FIRST).shows("other"));

    let mut panel = test.panel(FIRST);
    assert!(!panel.is_modified() && panel.shows("Line 2, column 1"));
    assert!(test.status().unwrap().contains("was read again"));
    panel = test.panel(FIRST);
    panel.type_text("x");
    panel.save().unwrap();
    assert!(test.dialog().is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\nxother");
}

#[test]
fn another_program____changes_a_file_with_changes____lets_the_user_choose() {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).type_text("x");

    replace(&path, "other");
    let notice = "Another program has changed this file.";
    test.wait_until(|test| test.panel(FIRST).shows(notice));
    let mut panel = test.panel(FIRST);
    assert!(panel.shows("xone") && panel.is_modified());
    panel.click("Show the new text");

    assert!(panel.shows("other") && !panel.is_modified() && !panel.shows(notice));
    panel.standard_command(StandardCommand::Undo);
    assert!(panel.shows("xone") && panel.is_modified());
}

#[test]
fn another_program____deletes_the_file____text_can_be_saved_again() {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST);

    fs::remove_file(&path).unwrap();
    test.wait_until(|test| test.panel(FIRST).shows("not there any more"));
    let mut panel = test.panel(FIRST);
    assert!(panel.is_modified());
    panel.save().unwrap();

    assert!(!panel.is_modified() && !panel.shows("not there any more"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
}

#[test]
fn another_program____deletes_the_file_and_writes_it_again____shows_the_new_text() {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST);

    fs::remove_file(&path).unwrap();
    test.wait_until(|test| test.panel(FIRST).is_modified());
    fs::write(path.with_extension("new"), "other").unwrap();
    fs::rename(path.with_extension("new"), &path).unwrap();
    test.wait_until(|test| test.panel(FIRST).shows("other"));

    assert!(!test.panel(FIRST).is_modified());
}

#[test]
fn another_program____writes_something_that_is_no_text____keeps_the_text() {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST);
    let other = path.with_extension("new");
    fs::write(&other, [0, 1, 2, 3, 4]).unwrap();

    fs::rename(&other, &path).unwrap();
    test.wait_until(|test| test.panel(FIRST).shows("can't be read"));

    let panel = test.panel(FIRST);
    assert!(panel.shows("one") && panel.is_modified());
}

#[test]
fn save_as____not_possible____says_why() {
    let mut test = harness();
    test.command("editor.new");
    test.panel(FIRST).save().unwrap();

    test.answer_dialog(DialogChoice::File("/none/a.txt".into()));

    let dialog = test.dialog().unwrap();
    assert_eq!(dialog.title, "The text was not saved");
}

#[test]
fn undo____until_nothing_is_left____is_offered_only_as_long_as_it_works() {
    use StandardCommand::{Redo, Undo};
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    let mut panel = test.panel(FIRST);
    assert!(!panel.can(Undo) && !panel.can(Redo) && panel.can(StandardCommand::SaveAs));
    panel.type_text("x");

    panel.standard_command(Undo);
    assert!(panel.shows("one") && !panel.is_modified());
    assert!(!panel.can(Undo) && panel.can(Redo));
    panel.standard_command(Redo);

    assert!(panel.shows("xone") && panel.is_modified());
}

#[test]
fn restore____files_were_open____are_there_again_with_the_cursor() {
    let (_dir, path) = file("a.txt", "one\ntwo\n");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST).press_key(Key::ArrowDown, Modifiers::NONE);
    let state = test.save();
    fs::write(&path, "ONE\nTWO\n").unwrap();

    let mut test = harness();
    test.restore(&state).unwrap();

    let panel = test.panel(FIRST);
    assert!(panel.shows("TWO") && panel.shows("Line 2, column 1"));
    assert_eq!(panel.title(), "a.txt");
}

#[test]
fn restore____file_is_gone____can_be_tried_again() {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();
    test.panel(FIRST);
    let state = test.save();
    fs::remove_file(&path).unwrap();
    let mut test = harness();
    test.restore(&state).unwrap();

    let mut panel = test.panel(FIRST);
    assert!(panel.shows("was not opened"), "{}", panel.text());
    fs::write(&path, "two").unwrap();
    panel.click("Try again");

    assert!(test.panel(FIRST).shows("two"));
}

#[rstest]
#[case::nothing(b"")]
#[case::other(b"[1, 2]")]
fn restore____damaged_state____is_refused(#[case] state: &[u8]) {
    let mut test = harness();

    assert!(test.restore(state).is_err());

    test.command("editor.new");
    test.panel(FIRST).type_text("x");
}

#[test]
fn panel____small_and_large____fits() {
    let (_dir, path) = file("a.txt", "one\ntwo\n");
    let mut test = harness();
    test.open_file(&path).unwrap();
    let mut panel = test.panel(FIRST);

    for size in [vec2(20.0, 20.0), vec2(1.0, 1.0), vec2(2000.0, 1000.0)] {
        panel.resize(size);
    }

    assert!(panel.shows("one"));
    panel.check_current();
}

/// A file with three lines, in which the user has begun to look for something.
fn finding(wanted: &str) -> (TempDir, Harness<Editor>) {
    let (dir, path) = file("a.txt", "one\ntwo ones\nnone");
    let mut test = harness();
    test.open_file(&path).unwrap();
    let mut panel = test.panel(FIRST);
    panel.standard_command(StandardCommand::Find);
    panel.type_text(wanted);
    (dir, test)
}

#[test]
fn find____while_typing____goes_to_the_first_match() {
    let (_dir, mut test) = finding("one");
    let mut panel = test.panel(FIRST);
    assert!(panel.shows("Line 1, column 4"));

    panel.type_text("s");

    assert!(panel.shows("Line 2, column 9"), "{}", panel.text());
    assert!(!panel.is_modified() && !panel.shows("Not found"));
    panel.type_text("x");
    assert!(panel.shows("Not found") && panel.shows("Line 1, column 1"));
}

#[test]
fn find____next_and_previous____go_round() {
    let (_dir, mut test) = finding("one");
    let mut panel = test.panel(FIRST);

    panel.press_key(Key::Enter, Modifiers::NONE);
    assert!(panel.shows("Line 2, column 8"));
    panel.click("Next");
    assert!(panel.shows("Line 3, column 5"));
    panel.press_key(Key::F3, Modifiers::NONE);
    assert!(panel.shows("Line 1, column 4"));
    panel.click("Previous");

    assert!(panel.shows("Line 3, column 5"));
}

#[test]
fn find____closed____goes_on_in_the_text() {
    let (_dir, mut test) = finding("two");
    let mut panel = test.panel(FIRST);

    panel.press_key(Key::Escape, Modifiers::NONE);
    assert!(!panel.shows("Previous"));
    panel.type_text("x");
    assert!(panel.shows("x ones"));
    panel.press_key(Key::F3, Modifiers::NONE);
    assert!(!panel.shows("Previous") && panel.shows("x ones"));
    // The selected text is what to look for next.
    panel.press_key(Key::End, Modifiers::SHIFT);
    panel.standard_command(StandardCommand::Find);
    panel.press_key(Key::Enter, Modifiers::NONE);

    assert!(panel.shows(" ones") && panel.shows("Line 2, column 7"));
}

#[test]
fn settings____tab_width_changed____counts_for_open_texts_and_is_kept() {
    let (_dir, path) = file("a.txt", "one");
    let mut test = harness();
    test.open_file(&path).unwrap();

    let mut page = test.panel(SETTINGS);
    // Takes the keyboard. There is nothing at this place.
    page.click_at(page.rect().center());
    // The first two are for the size of the text.
    for _ in 0..3 {
        page.press_key(Key::Tab, Modifiers::NONE);
    }
    page.press_key(Key::ArrowRight, Modifiers::NONE);

    let mut panel = test.panel(FIRST);
    panel.click_at(panel.rect().center());
    panel.press_key(Key::Tab, Modifiers::NONE);
    assert!(panel.shows("Line 1, column 6"));
    let state = test.save();
    let mut test = harness();
    test.restore(&state).unwrap();
    assert_eq!(test.save(), state);
}

/// A panel with this text and the keys of Vim.
fn with_vim(text: &str) -> (TempDir, Harness<Editor>) {
    let (dir, path) = file("a.txt", text);
    let mut test = harness();
    test.restore(br#"{"settings":{"has_vim_keys":true}}"#)
        .unwrap();
    test.open_file(&path).unwrap();
    (dir, test)
}

#[test]
fn vim____normal_mode____takes_shortcuts_and_shows_the_mode() {
    let (_dir, mut test) = with_vim("one two");
    let mut panel = test.panel(FIRST);
    assert!(panel.shows("NORMAL"));
    assert_eq!(panel.takes("Mod+F"), !cfg!(target_os = "macos"));
    assert!(!panel.takes("Mod+S"));

    panel.type_text("d");
    assert!(panel.shows("NORMAL d"));
    panel.type_text("wi");

    assert!(panel.shows("two") && panel.shows("INSERT"));
    assert!(!panel.takes("Mod+F"));
}

#[test]
fn vim____two_texts____share_what_was_deleted() {
    let (dir, mut test) = with_vim("one\n");
    let second = dir.path().join("b.txt");
    fs::write(&second, "two\n").unwrap();

    test.panel(FIRST).type_text("dd");
    test.open_file(&second).unwrap();
    test.panel(SECOND).type_text("p");

    test.panel(SECOND).save().unwrap();
    assert_eq!(fs::read_to_string(&second).unwrap(), "two\none\n");
}

#[test]
fn vim____find_closed____goes_on_at_the_start_of_the_match() {
    let (_dir, mut test) = with_vim("one two");
    let mut panel = test.panel(FIRST);

    panel.standard_command(StandardCommand::Find);
    panel.type_text("two");
    panel.press_key(Key::Escape, Modifiers::NONE);

    assert!(panel.shows("Line 1, column 5"));
    panel.type_text("x");
    assert!(panel.shows("one wo"));
}

#[test]
fn vim____turned_off____types_text_again() {
    let (_dir, mut test) = with_vim("one");
    test.panel(FIRST).type_text("ix");

    test.panel(SETTINGS).click("Keys of Vim");

    let mut panel = test.panel(FIRST);
    assert!(!panel.shows("NORMAL") && !panel.shows("INSERT"));
    panel.click_at(panel.rect().center());
    panel.type_text("d");
    assert!(panel.shows("xoned"));
}

/// Types a line such as `:w`.
fn line(test: &mut Harness<Editor>, line: &str) {
    test.panel(FIRST).type_text(line);
    test.panel(FIRST).press_key(Key::Enter, Modifiers::NONE);
}

#[test]
fn vim____write_and_quit____saves_and_closes() {
    let (dir, mut test) = with_vim("one");
    let path = dir.path().join("a.txt");
    test.panel(FIRST).type_text("x");

    line(&mut test, ":w");
    assert_eq!(fs::read_to_string(&path).unwrap(), "ne");
    test.panel(FIRST).type_text("x");
    line(&mut test, ":q");
    // The shell asks about the change.
    assert!(test.is_open(FIRST) && test.panel(FIRST).is_modified());
    line(&mut test, ":wq");

    assert!(!test.is_open(FIRST));
    assert_eq!(fs::read_to_string(&path).unwrap(), "e");
}

#[rstest]
#[case::replaced(DialogChoice::Button(0), false, "ne")]
#[case::cancelled(DialogChoice::Button(1), true, "other program")]
fn vim____write_and_quit_after_another_program____waits_for_the_answer(
    #[case] choice: DialogChoice,
    #[case] is_open: bool,
    #[case] expected: &str,
) {
    let (dir, mut test) = with_vim("one");
    let path = dir.path().join("a.txt");
    test.panel(FIRST).type_text("x");
    fs::write(&path, "other program").unwrap();

    line(&mut test, ":wq");
    assert!(test.is_open(FIRST));
    test.answer_dialog(choice);

    assert_eq!(test.is_open(FIRST), is_open);
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn vim____quit_without_saving____leaves_the_file_as_it_was() {
    let (dir, mut test) = with_vim("one");
    test.panel(FIRST).type_text("x");

    line(&mut test, ":q!");

    assert!(!test.is_open(FIRST));
    assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "one");
}

#[test]
fn vim____write_and_quit_a_new_text____closes_it_once_it_has_a_place() {
    let (dir, mut test) = with_vim("one");
    test.command("editor.new");
    let path = dir.path().join("b.txt");
    let save = |test: &mut Harness<Editor>, choice| {
        let mut panel = test.panel(SECOND);
        panel.type_text(":wq");
        panel.press_key(Key::Enter, Modifiers::NONE);
        assert!(test.is_open(SECOND));
        test.answer_dialog(choice);
    };
    test.panel(SECOND).type_text("itwo");
    test.panel(SECOND).press_key(Key::Escape, Modifiers::NONE);

    save(&mut test, DialogChoice::Nothing);
    assert!(test.is_open(SECOND));
    save(&mut test, DialogChoice::File(path.clone()));

    assert!(!test.is_open(SECOND));
    assert_eq!(fs::read_to_string(path).unwrap(), "two");
}

#[test]
fn vim____search____marks_the_matches_while_typing() {
    let (_dir, mut test) = with_vim("one two");
    let mut panel = test.panel(FIRST);

    panel.type_text("/two");

    assert!(panel.shows("/two") && panel.shows("Line 1, column 5"));
}
