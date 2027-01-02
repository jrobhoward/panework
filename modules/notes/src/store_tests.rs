#![allow(non_snake_case)]

use super::*;

fn store(texts: &[&str]) -> Store {
    let mut store = Store::default();
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            store.add();
        }
        store.selected_text().unwrap().push_str(text);
    }
    store
}

fn texts(store: &Store) -> Vec<String> {
    let notes = store.list().notes.into_iter();
    notes.map(|note| note.text).collect()
}

#[test]
fn title____empty_first_line____has_placeholder() {
    assert_eq!(title(""), "Empty note");
    assert_eq!(title("  \nsecond"), "Empty note");
}

#[test]
fn title____long_line____is_cut_between_characters() {
    let note = "é".repeat(30);

    let title = title(&note);

    assert_eq!(title, format!("{}…", "é".repeat(24)));
}

#[test]
fn delete_selected____in_the_middle____selects_the_next() {
    let mut store = store(&["a", "b", "c"]);
    store.select(2);

    store.delete_selected();

    assert_eq!(texts(&store), ["a", "c"]);
    assert_eq!(store.selected_text().unwrap(), "c");
}

#[test]
fn delete_selected____only_note____leaves_none() {
    let mut store = store(&["a"]);

    store.delete_selected();

    assert_eq!(store.selected(), None);
    assert!(texts(&store).is_empty());
    // Also after a restart.
    let saved = store.save(&Tabs::default(), &Settings::default());
    let (mut store, ..) = Store::restore(&saved).unwrap();
    assert_eq!(store.selected(), None);
    store.add();
    assert_eq!(store.selected(), Some(1));
}

#[test]
fn delete_selected____none_selected____keeps_all() {
    let mut store = store(&["a", "b"]);
    store.select_none();

    store.delete_selected();

    assert_eq!(texts(&store), ["a", "b"]);
}

#[test]
fn restore____saved____gives_the_same_notes() {
    let mut before = store(&["a", "bé\n2", ""]);
    before.select(2);
    let mut tabs = Tabs::default();
    tabs.open("t".to_owned(), 3);
    let settings = serde_json::from_str(r#"{ "text_size": 20 }"#).unwrap();

    let saved = before.save(&tabs, &settings);
    let (after, tabs, settings_after) = Store::restore(&saved).unwrap();

    assert_eq!(tabs.find(3), Some("t"));
    assert_eq!(texts(&after), ["a", "bé\n2", ""]);
    assert_eq!(after.selected(), Some(2));
    assert_eq!(settings_after, settings);
}

#[test]
fn restore____selected_note_is_missing____selects_another() {
    let state = br#"{ "version": 1, "selected": 9, "notes": [{ "id": 4, "text": "a" }] }"#;

    let (mut store, _, settings) = Store::restore(state).unwrap();

    assert_eq!(store.selected_text().unwrap(), "a");
    // This state is from before there were settings.
    assert_eq!(settings, Settings::default());
}

#[test]
fn restore____unusable____is_an_error() {
    let states = [
        "",
        "junk",
        r#"{ "version": 2, "selected": 1, "notes": [{ "id": 1, "text": "" }] }"#,
        r#"{ "version": 1, "selected": 1, "notes": [{ "id": 1, "text": "" }, { "id": 1, "text": "" }] }"#,
    ];
    for state in states {
        assert!(Store::restore(state.as_bytes()).is_err(), "{state}");
    }
}
