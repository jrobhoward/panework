//! The panels, without the shell and without other modules.
#![allow(non_snake_case)]

use panework::testing::{DialogChoice, DialogContent, Harness};
use tempfile::TempDir;

use notes_data::LIST;

use super::*;

const TAB: &str = "notes.note#1";
/// The hint in an empty editor.
const EDITOR: &str = "Type a note";

fn harness() -> Harness<Notes> {
    Harness::new(include_str!("../module.json"))
}

/// With one new note that has this text.
fn with_note(text: &str) -> Harness<Notes> {
    let mut test = harness();
    test.command("notes.new");
    // The command gives the focus to the editor.
    test.panel(MAIN).type_text(text);
    test
}

fn texts(test: &mut Harness<Notes>) -> Vec<String> {
    let notes = test.call(LIST, &()).unwrap().notes.into_iter();
    notes.map(|note| note.text).collect()
}

/// The text of the newest note. A program that was never used before has an empty one already.
fn last(test: &mut Harness<Notes>) -> String {
    texts(test).pop().unwrap()
}

#[test]
fn new____text_is_typed____is_listed_saved_and_reported() {
    let mut test = with_note("Buy milk");
    assert!(test.panel(MAIN).widget("Buy milk").on.is_some());
    assert_eq!(test.take_changes(), ["notes.store"]);
    let state = test.save();

    let mut test = harness();
    test.restore(&state).unwrap();

    assert!(texts(&mut test).contains(&"Buy milk".to_owned()));
}

#[test]
fn delete____no_note_is_left____is_disabled() {
    let mut test = with_note("Buy milk");

    for _ in texts(&mut test) {
        assert!(test.panel(MAIN).widget("Delete").enabled);
        test.panel(MAIN).click("Delete");
        if test.selection().is_empty() {
            break;
        }
    }

    assert!(!test.panel(MAIN).widget("Delete").enabled);
    assert!(test.panel(MAIN).shows("No note is selected."));
}

#[test]
fn double_click____note____is_edited_in_a_tab_until_it_is_saved() {
    let mut test = with_note("Buy milk");

    test.panel(MAIN).double_click("Buy milk");
    let mut tab = test.panel(TAB);
    assert!(!tab.is_modified() && !tab.widget("Save").enabled);
    tab.type_text(" and bread");
    assert!(tab.is_modified());
    assert_eq!(last(&mut test), "Buy milk");

    test.panel(TAB).click("Save");

    assert!(!test.panel(TAB).is_modified());
    assert_eq!(last(&mut test), "Buy milk and bread");
    assert_eq!(test.panel(TAB).title(), "Buy milk and bread");
}

#[test]
fn tab____changed_in_both_places____says_so() {
    let mut test = with_note("Buy milk");
    test.command("notes.open");
    test.panel(TAB).type_text("!");

    test.command("notes.show");
    test.panel(MAIN).type_text("?");

    let warning = "This note was changed elsewhere. Saving replaces that.";
    assert!(test.panel(TAB).shows(warning));
    test.panel(TAB).save().unwrap();
    assert!(!test.panel(TAB).shows(warning));
}

#[test]
fn undo____text_was_typed____takes_it_back() {
    let mut test = with_note("Buy milk");

    test.panel(MAIN).standard_command(StandardCommand::Undo);
    assert_eq!(last(&mut test), "");
    test.panel(MAIN).standard_command(StandardCommand::Redo);

    assert_eq!(last(&mut test), "Buy milk");
}

#[test]
fn save_as____file_is_chosen____has_the_text() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("milk.txt");
    let mut test = with_note("Buy milk");

    test.command("notes.save-as");
    let dialog = test.dialog().unwrap();
    test.answer_dialog(DialogChoice::File(path.clone()));

    assert!(matches!(
        &dialog.content,
        DialogContent::SaveFile { file_name, .. } if file_name == "Buy milk.txt"
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "Buy milk");
    let status = test.status().unwrap();
    assert!(status.starts_with("The note was saved as"), "{status}");
}

#[test]
fn save_as____not_possible____asks_the_user_to_read_why() {
    let dir = TempDir::new().unwrap();
    let mut test = with_note("Buy milk");

    test.command("notes.save-as");
    let path = dir.path().join("missing").join("milk.txt");
    test.answer_dialog(DialogChoice::File(path));

    assert_eq!(test.dialog().unwrap().title, "The note was not saved");
    test.answer_dialog(DialogChoice::Button(0));
    assert!(test.dialog().is_none());
}

#[test]
fn drop____text____is_added_to_the_note() {
    let mut test = with_note("Buy milk");
    let mut panel = test.panel(MAIN);
    let editor = panel.widget(EDITOR).rect.center();
    let kind = kind::TEXT.to_owned();
    let data = b"and bread".to_vec();

    assert!(panel.drop_at(editor, &[SelectionItem { kind, data }]));

    assert_eq!(panel.widget(EDITOR).value, "Buy milk\nand bread");
    panel.check_current();
    assert_eq!(last(&mut test), "Buy milk\nand bread");
}

#[test]
fn select____in_another_module____shows_that_note() {
    let mut test = with_note("Buy milk");
    let first = test.selection();
    test.command("notes.new");
    test.panel(MAIN).type_text("Call Ada");
    assert_ne!(test.selection(), first);

    test.select(&first);

    assert_eq!(test.panel(MAIN).widget("Buy milk").on, Some(true));
    assert_eq!(test.panel(MAIN).widget("Call Ada").on, Some(false));
    test.command("notes.delete");
    assert_eq!(last(&mut test), "Call Ada");
}

#[test]
fn right_click____note____selects_it_and_offers_its_commands() {
    let mut test = with_note("Buy milk");
    let first = test.selection();
    test.command("notes.new");
    test.panel(MAIN).type_text("Call Ada");

    test.panel(MAIN).right_click("Buy milk");

    assert_eq!(test.selection(), first);
    assert_eq!(test.panel(MAIN).widget("Buy milk").on, Some(true));
    let commands = ["notes.open", "notes.save-as", "notes.delete"];
    assert_eq!(test.menu().unwrap(), commands);
    test.choose("notes.delete");
    assert!(!texts(&mut test).contains(&"Buy milk".to_owned()));
    assert_eq!(last(&mut test), "Call Ada");
}

#[test]
fn long_touch____note____offers_its_commands() {
    let mut test = with_note("Buy milk");

    test.panel(MAIN).long_touch("Buy milk");

    assert!(test.menu().is_some());
    assert!(!test.panel(MAIN).shows("There is no menu"));
}

#[test]
fn right_click____selected_elsewhere_before____has_a_menu_all_the_same() {
    let mut test = with_note("Buy milk");
    let note = test.selection();
    test.select(&note);

    test.panel(MAIN).right_click("Buy milk");

    assert!(test.menu().is_some());
}
