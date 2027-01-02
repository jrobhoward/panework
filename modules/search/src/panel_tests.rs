//! The panel and the settings page, without the shell and without the module `notes`.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::rc::Rc;

use notes_data::SERVICE;
use panework::ServiceError;
use panework::egui::pos2;
use panework::testing::Harness;

use super::*;

const PANEL: &str = "search.results";
const FIELD: &str = "Search the notes";
const NOTES: &str = r#"[{ "id": 1, "title": "Shopping", "text": "Shopping\nMilk and bread" },
    { "id": 2, "title": "Dentist", "text": "Dentist\nOn Thursday" },
    { "id": 3, "title": "Milk", "text": "Milk\nmakes tea better" }]"#;

fn harness() -> Harness<Search> {
    Harness::new(include_str!("../module.json"))
}

/// With a store that has these notes.
fn with_notes() -> Harness<Search> {
    let mut test = harness();
    test.serve(SERVICE, |method, _| match method {
        "list" => Ok(NOTES.as_bytes().to_vec()),
        "select" => Ok(b"null".to_vec()),
        _ => Err(ServiceError::new("no such method")),
    });
    test
}

#[test]
fn panel____query____leaves_what_matches() {
    let mut test = with_notes();
    let mut panel = test.panel(PANEL);
    assert!(panel.shows("3 of 3 notes"));

    panel.click(FIELD);
    panel.type_text("milk");

    assert!(panel.shows("2 of 3 notes"), "{}", panel.text());
    assert!(panel.shows("Shopping") && !panel.shows("Dentist"));
}

#[test]
fn panel____opened_by_the_command____can_be_typed_in_at_once() {
    let mut test = with_notes();

    test.command("search.open");
    let mut panel = test.panel(PANEL);
    panel.type_text("thursday");

    assert!(panel.shows("1 of 3 notes"));
}

#[test]
fn settings____case_matters____counts_at_once_and_is_saved() {
    let mut test = with_notes();
    test.command("search.open");
    test.panel(PANEL).type_text("milk");

    test.panel("search.settings")
        .click("Tell upper from lower case");

    assert!(test.panel(PANEL).shows("0 of 3 notes"));
    let state = test.save();
    let mut test = harness();
    test.restore(&state).unwrap();
    let page = test.panel("search.settings");
    assert_eq!(page.widget("Tell upper from lower case").on, Some(true));
}

#[test]
fn service_changed____other_notes____are_shown() {
    let notes = Rc::new(RefCell::new("[]"));
    let mut test = harness();
    let served = Rc::clone(&notes);
    test.serve(SERVICE, move |_, _| Ok(served.borrow().as_bytes().to_vec()));
    assert!(test.panel(PANEL).shows("0 of 0 notes"));

    notes.replace(NOTES);
    test.service_changed(SERVICE);

    assert!(test.panel(PANEL).shows("3 of 3 notes"));
}

#[test]
fn panel____no_notes_to_be_had____says_why() {
    let mut test = harness();
    assert!(
        test.panel(PANEL)
            .shows("The notes can't be searched: the other module failed.")
    );

    test.serve(SERVICE, |_, _| Ok(b"nonsense".to_vec()));
    test.service_changed(SERVICE);
    assert!(
        test.panel(PANEL)
            .shows("The notes can't be searched: the data can't be read.")
    );
}

#[test]
fn click____note____is_opened_in_the_other_module() {
    let mut test = with_notes();
    test.panel(PANEL).click("Dentist");
    // There is no such command yet.
    let problem = "The note can't be opened: not found.";
    assert!(test.panel(PANEL).shows(problem));

    test.allow_command("notes.show");
    test.panel(PANEL).click("Dentist");

    assert_eq!(test.take_commands(), ["notes.show"]);
    assert!(!test.panel(PANEL).shows(problem));
}

#[test]
fn drag____note____is_a_note_and_a_text() {
    let mut test = with_notes();

    let dragged = test.panel(PANEL).drag("Dentist", pos2(400.0, 500.0));

    let dragged = dragged.unwrap();
    assert_eq!(dragged.label, "Dentist");
    let items = dragged.items.iter();
    let items: Vec<_> = items
        .map(|item| (item.kind.as_str(), &item.data[..]))
        .collect();
    assert_eq!(
        items,
        [
            ("notes.note", &b"2"[..]),
            (kind::TEXT, b"Dentist\nOn Thursday")
        ]
    );
}

#[test]
fn select____note_in_another_module____is_highlighted() {
    let mut test = with_notes();
    assert_eq!(test.panel(PANEL).widget("Dentist").on, Some(false));

    test.select(&[SelectionItem {
        kind: "notes.note".to_owned(),
        data: b"2".to_vec(),
    }]);

    assert_eq!(test.panel(PANEL).widget("Dentist").on, Some(true));
    assert_eq!(test.panel(PANEL).widget("Shopping").on, Some(false));
}
