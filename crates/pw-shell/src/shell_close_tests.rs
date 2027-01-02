#![allow(non_snake_case)]

use super::*;

/// `crashy` under another ID, with commands that open and close a copy of its panel.
const CLOSES: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "shell.commands", "version": "^1.2" }],
    "contributes": {
        "panels": [{ "id": "m.copies", "title": "Copy", "many": true }],
        "commands": [{ "id": "m.open-copy", "title": "Open" }, { "id": "m.close-copy", "title": "Close" },
            { "id": "m.modify", "title": "Modify" }] } }"#;
const COPY: &str = "m.copies#1";

fn window_with_copy() -> Window {
    let modules = ModulesDir::new().with_module_as("m", "crashy", CLOSES);
    let mut window = Window::new(modules);
    window.command("m.open-copy");
    assert_eq!(window.tabs(), [COPY]);
    window
}

#[test]
fn close_panel____by_a_module____closes_the_tab() {
    let mut window = window_with_copy();

    window.command("m.close-copy");

    assert!(window.tabs().is_empty());
}

#[test]
fn close_panel____by_a_module_with_changes____asks_first() {
    let mut window = window_with_copy();
    window.command("m.modify");

    window.command("m.close-copy");

    assert!(window.shows("Save the changes?"));
    window.click_text("Cancel");
    assert_eq!(window.tabs(), [COPY]);
    // The request is not repeated.
    window.frame(vec![]);
    assert!(!window.shows("Save the changes?"));
}
