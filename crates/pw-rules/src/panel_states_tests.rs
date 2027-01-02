#![allow(non_snake_case)]

use pw_manifest::ModuleManifest;

use super::*;

fn panel() -> PanelInfo {
    let json = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
        "contributes": { "panels": [{ "id": "p", "title": "P", "many": true }] } }"#;
    let manifest = ModuleManifest::parse(json.as_bytes()).unwrap();
    manifest.contributes.panels[0].clone()
}

#[test]
fn open____others_are_open____takes_the_first_free_number() {
    let states = PanelStates::default();
    states.restore("p#2", "Two");

    assert_eq!(states.open(&panel()).as_deref(), Some("p#1"));
    assert_eq!(states.open(&panel()).as_deref(), Some("p#3"));
    states.close("p#1");

    assert_eq!(states.open(&panel()).as_deref(), Some("p#1"));
    assert_eq!(states.title("p#2").as_deref(), Some("Two"));
}

#[test]
fn open____again_and_again____stops_at_the_limit() {
    let states = PanelStates::default();

    let opened = (0..1000).filter(|_| states.open(&panel()).is_some());

    assert_eq!(opened.count(), 100);
}

#[test]
fn open____number_used_before____knows_nothing_of_the_old_copy() {
    let states = PanelStates::default();
    let id = states.open(&panel()).unwrap();
    states.set(&id, "Old", true);
    states.close(&id);

    assert_eq!(states.open(&panel()), Some(id.clone()));

    assert_eq!(states.title(&id), None);
    assert!(states.modified().is_empty());
}

#[test]
fn set_commands____many____keeps_each_once_and_the_rest() {
    use StandardCommand::{Find, Redo, SaveAs, Undo};
    let states = PanelStates::default();
    states.set("p#1", "A", true);

    assert!(states.set_commands("p#1", &[SaveAs, Find, Undo].repeat(1000)));
    assert!(!states.set_commands("p#1", &[Undo, Find, SaveAs]));

    let can_run = |command| states.can_run("p#1", command);
    let all = [Undo, Redo, Find, SaveAs];
    assert_eq!(all.map(can_run), [true, false, true, true]);
    assert_eq!(states.0.borrow()["p#1"].commands.len(), 3);
    assert!(!states.set("p#1", "A", true));
    assert!(can_run(Undo));
    states.close("p#1");
    assert!(!can_run(Undo));
}

#[test]
fn set____same_again____changes_nothing() {
    let states = PanelStates::default();

    assert!(states.set("p#1", "A", false));
    assert!(!states.set("p#1", "A", false));
    assert!(states.set("p#1", "A", true));

    assert_eq!(states.modified(), ["p#1"]);
}

#[test]
fn title____long_or_with_line_breaks____fits_on_a_tab() {
    let states = PanelStates::default();

    states.set("a", &format!(" x\n{}", "é".repeat(100)), false);
    states.set("b", " \n ", false);

    assert_eq!(states.title("a").unwrap().chars().count(), 61);
    assert_eq!(states.title("b"), None);
}
