//! The panel and the settings page, without the shell and without the module `notes`.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::rc::Rc;

use modshell_sdk::ServiceError;
use modshell_sdk::testing::Harness;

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
    test.serve(STORE, |method, _| match method {
        "list" => Ok(NOTES.as_bytes().to_vec()),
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
    test.serve(STORE, move |_, _| Ok(served.borrow().as_bytes().to_vec()));
    assert!(test.panel(PANEL).shows("0 of 0 notes"));

    notes.replace(NOTES);
    test.service_changed(STORE);

    assert!(test.panel(PANEL).shows("3 of 3 notes"));
}

#[test]
fn panel____no_notes_to_be_had____says_why() {
    let mut test = harness();
    assert!(
        test.panel(PANEL)
            .shows("The notes can't be searched: the other module failed.")
    );

    test.serve(STORE, |_, _| Ok(b"nonsense".to_vec()));
    test.service_changed(STORE);
    assert!(
        test.panel(PANEL)
            .shows("The notes can't be searched: expected")
    );
}
