#![allow(non_snake_case)]

use super::*;

const PANEL: &str = "notes.note#1";

/// Note 1 has the text `a` and is open in a tab.
fn open() -> (Tabs, Store) {
    let mut store = Store::default();
    store.set_text(1, "a".to_owned());
    let mut tabs = Tabs::default();
    tabs.open(PANEL.to_owned(), 1);
    (tabs, store)
}

fn edit(tabs: &mut Tabs, store: &Store, text: &str) {
    tabs.edit(PANEL, text.to_owned(), store);
}

#[test]
fn edit____not_saved____changes_only_the_tab() {
    let (mut tabs, mut store) = open();

    edit(&mut tabs, &store, "b");

    assert!(tabs.is_modified(PANEL));
    assert_eq!(tabs.text(PANEL, &store).unwrap(), "b");
    assert_eq!(tabs.titles(&store), [(PANEL.to_owned(), "b".to_owned())]);
    assert_eq!(store.text(1), Some("a"));
    assert!(tabs.save(PANEL, &mut store));
    assert!(!tabs.is_modified(PANEL) && !tabs.save(PANEL, &mut store));
    assert_eq!(store.text(1), Some("b"));
}

#[test]
fn edit____back_to_the_saved_text____is_not_modified() {
    let (mut tabs, store) = open();
    edit(&mut tabs, &store, "ab");

    edit(&mut tabs, &store, "a");

    assert!(!tabs.is_modified(PANEL));
}

#[test]
fn text____note_changed_elsewhere____follows_unless_there_is_a_draft() {
    let (mut tabs, mut store) = open();
    store.set_text(1, "b".to_owned());
    assert_eq!(tabs.text(PANEL, &store).unwrap(), "b");
    edit(&mut tabs, &store, "draft");
    assert!(!tabs.has_conflict(PANEL, &store));

    store.set_text(1, "c".to_owned());

    assert!(tabs.has_conflict(PANEL, &store));
    assert_eq!(tabs.text(PANEL, &store).unwrap(), "draft");
}

#[test]
fn retain____note_deleted____forgets_the_tab_even_if_the_id_is_used_again() {
    let (mut tabs, mut store) = open();
    edit(&mut tabs, &store, "draft");

    store.delete_selected();
    tabs.retain(&store);
    store.add();

    assert!(store.text(1).is_some());
    assert_eq!(tabs.text(PANEL, &store), None);
    assert!(!tabs.is_modified(PANEL));
    // Nothing happens if it is typed into all the same.
    edit(&mut tabs, &store, "x");
    assert!(!tabs.save(PANEL, &mut store));
}

#[test]
fn restore____saved____has_no_drafts_and_no_missing_notes() {
    let (mut tabs, store) = open();
    edit(&mut tabs, &store, "draft");
    let mut notes = tabs.notes();
    notes.insert("notes.note#2".to_owned(), 99);

    let tabs = Tabs::restore(notes, &store);

    assert_eq!(tabs.find(1), Some(PANEL));
    assert_eq!(tabs.find(99), None);
    assert!(!tabs.is_modified(PANEL));
}
