#![allow(non_snake_case)]

use super::*;

/// `crashy` under another ID, with a command that has its panel take Ctrl+F and F6.
const TAKES_KEYS: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "shell.commands", "version": "^1.1" }],
    "contributes": {
        "panels": [{ "id": "m.main", "title": "Main", "open": true }],
        "commands": [{ "id": "m.offer", "title": "Offer" }, { "id": "m.take-keys", "title": "Take keys" }]
    } }"#;

#[test]
fn take_keys____panel_has_the_focus____are_no_shortcuts_but_f6_leads_on() {
    let state = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module_as("m", "crashy", TAKES_KEYS);
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    let answer = |window: &mut Window| {
        window.shell.save();
        fs::read_to_string(state.path().join("module-m.state")).unwrap()
    };
    window.command("m.offer");
    window.click(EDITOR);

    window.key(Key::F, Modifiers::COMMAND);
    assert_eq!(answer(&mut window), "Find in m.main");
    window.command("m.take-keys");
    window.command("m.offer");
    window.key(Key::F, Modifiers::COMMAND);

    assert_eq!(answer(&mut window), "done");
    assert_eq!(window.focused(), ["m.main"]);
    // The menu still does it.
    window.run(&Action::FindCommand);
    window.key(Key::Escape, Modifiers::NONE);
    window.key(Key::F6, Modifiers::NONE);
    assert!(window.focused().is_empty());
}
