use egui::{TouchDeviceId, TouchId, TouchPhase};

use super::*;

/// The module `m` asks for a menu after a right click in its panel. The module `other` has a command for it, and one that
/// can't run.
const ASKING: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "shell.menus", "version": "^1.0" }],
    "contributes": {
        "commands": [{ "id": "m.select", "title": "Select", "panel": "m.main", "shortcut": "Mod+J" },
            { "id": "m.open-copy", "title": "Open a copy" }, { "id": "m.panic", "title": "Fail" }],
        "context_menus": [{ "kind": "crashy.text", "command": "m.open-copy" },
            { "kind": "crashy.text", "command": "m.select" }],
        "panels": [{ "id": "m.main", "title": "Main", "open": true },
            { "id": "m.copies", "title": "Copy", "many": true }] } }"#;
const OTHER: &str = r#"{ "manifest_version": 1, "id": "other", "version": "1.0.0", "abi": 2,
    "contributes": {
        "commands": [{ "id": "other.select", "title": "Select elsewhere", "panel": "other.main" },
            { "id": "other.needy", "title": "Needs more", "needs": "another" }],
        "context_menus": [{ "kind": "crashy.text", "command": "other.select" },
            { "kind": "crashy.text", "command": "other.needy" }],
        "panels": [{ "id": "other.main", "title": "Other", "dock": "bottom" }] } }"#;
/// A place in the panel of `m`, with nothing there.
const PLACE: Pos2 = pos2(300.0, 300.0);
/// What is in the menu.
const ITEMS: [&str; 4] = ["Open a copy", "Select", "Select elsewhere", "Needs more"];

/// With something selected in the panel of `m`, which has the focus.
fn window() -> Window {
    let modules = ModulesDir::new()
        .with_module_as("m", "crashy", ASKING)
        .with_module_as("other", "crashy", OTHER);
    let mut window = Window::new(modules);
    window.shell.open_tab("other.main".to_owned());
    window.command("m.select");
    assert_eq!(window.focused(), ["m.main"]);
    window
}

fn is_open(window: &mut Window) -> bool {
    let catalogue = &window.shell.panels.catalogue;
    let is_open = catalogue.context_menu().is_some();
    assert_eq!(window.shell.selection_menu.is_some(), is_open);
    assert_eq!(window.shows("Needs more"), is_open);
    is_open
}

fn press(window: &mut Window, keys: &[(Key, Modifiers)]) {
    for (key, modifiers) in keys {
        window.key(*key, *modifiers);
        window.frame(vec![]);
    }
}

#[test]
fn right_click____something_selected____shows_the_commands_of_all_modules_at_the_pointer() {
    let mut window = window();

    window.right_click(PLACE);

    let texts = window.texts();
    let place = |text: &str| {
        let mut texts = texts.iter().filter(|(shown, _)| shown == text);
        texts.next().unwrap().1
    };
    let places = ITEMS.map(place);
    assert!(places.is_sorted_by(|a, b| a.bottom() < b.top()));
    for rect in places {
        assert!(
            rect.left() > PLACE.x && rect.left() < PLACE.x + 20.0,
            "{rect}"
        );
    }
    assert!(places[0].top() > PLACE.y && places[0].top() < PLACE.y + 20.0);
    // The panel ends here.
    assert!(places[3].bottom() > split_height(), "{places:?}");
    assert!(window.shows("Ctrl+J"));
}

/// What winit tells of a finger. It moves the pointer too, and takes it away in the end.
fn finger(phase: TouchPhase) -> Vec<Event> {
    let touch = Event::Touch {
        device_id: TouchDeviceId(1),
        id: TouchId(1),
        phase,
        pos: PLACE,
        force: None,
    };
    match phase {
        TouchPhase::Start => vec![touch, Event::PointerMoved(PLACE), button(PLACE, true)],
        _ => vec![touch, button(PLACE, false), Event::PointerGone],
    }
}

#[test]
fn long_touch____something_selected____shows_a_menu_that_stays() {
    let mut window = window();

    window.frame(finger(TouchPhase::Start));
    let before = is_open(&mut window);
    for _ in 0..60 {
        window.frame(vec![]);
    }
    let during = is_open(&mut window);
    window.frame(finger(TouchPhase::End));
    for _ in 0..10 {
        window.frame(vec![]);
    }
    let after = is_open(&mut window);

    assert_eq!([before, during, after], [false, true, true]);
}

#[test]
fn right_click____nothing_selected____shows_no_menu() {
    let mut window = window();
    window.command("m.select");
    window.command("other.select");

    window.right_click(PLACE);

    assert!(!is_open(&mut window));
    assert_eq!(window.focused(), ["m.main"]);
}

#[test]
fn menu____item_clicked____runs_it_and_closes() {
    let mut window = window();
    window.right_click(PLACE);

    window.click_text("Open a copy");
    window.frame(vec![]);

    assert!(!is_open(&mut window));
    assert!(window.tabs().contains(&"m.copies#1"));
    assert_eq!(window.focused(), ["m.copies#1"]);
}

#[test]
fn menu____item_disabled____runs_nothing() {
    let mut window = window();
    window.right_click(PLACE);

    window.click_text("Needs more");

    assert!(!is_open(&mut window));
    assert!(window.shell.panels.catalogue.problems().is_empty());
}

#[rstest]
#[case::shift_f10(Key::F10, Modifiers::SHIFT)]
#[case::menu_key(Key::Menu, Modifiers::NONE)]
fn menu____opened_by_keyboard____runs_a_command_and_closes(
    #[case] key: Key,
    #[case] modifiers: Modifiers,
) {
    let mut window = window();

    press(&mut window, &[(key, modifiers)]);
    assert!(is_open(&mut window));
    assert!(window.focused().is_empty());
    let keys = [Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::Enter];
    press(&mut window, &keys.map(|key| (key, Modifiers::NONE)));

    assert!(!is_open(&mut window));
    // That is the third one.
    assert_eq!(window.focused(), ["other.main"]);
}

#[rstest]
#[case::escape(Key::Escape, Modifiers::NONE)]
#[case::same_key(Key::F10, Modifiers::SHIFT)]
#[case::key_of_the_menus(Key::F10, Modifiers::NONE)]
fn menu____closed_by_keyboard____panel_has_the_focus_again(
    #[case] key: Key,
    #[case] modifiers: Modifiers,
) {
    let mut window = window();
    window.right_click(PLACE);
    assert!(window.focused().is_empty());

    press(
        &mut window,
        &[(Key::ArrowDown, Modifiers::NONE), (key, modifiers)],
    );

    assert!(!is_open(&mut window));
    assert!(!window.shell.menus.is_open());
    assert_eq!(window.focused(), ["m.main"]);
}

#[test]
fn menu____opened_by_keyboard_in_another_panel____does_not_open() {
    let mut window = window();
    window.click(pos2(300.0, split_height() + 60.0));
    assert_eq!(window.focused(), ["other.main"]);

    press(&mut window, &[(Key::F10, Modifiers::SHIFT)]);

    // What is selected is in the other panel.
    assert!(!is_open(&mut window));
    assert_eq!(window.focused(), ["other.main"]);
}

#[test]
fn menu____click_on_another_panel____closes_and_leaves_the_focus_there() {
    let mut window = window();
    window.right_click(PLACE);

    window.click(pos2(100.0, split_height() + 100.0));
    window.frame(vec![]);

    assert!(!is_open(&mut window));
    assert_eq!(window.focused(), ["other.main"]);
}

#[test]
fn menu____right_click_elsewhere_in_the_panel____moves_there() {
    let mut window = window();
    window.right_click(PLACE);
    let first = window.place("Open a copy");

    let offset = vec2(-200.0, -50.0);
    window.right_click(PLACE + offset);

    assert!(is_open(&mut window));
    let moved = window.place("Open a copy") - first;
    assert!((moved - offset).length() < 1.0, "{moved}");
}

#[test]
fn menu____other_shortcut____closes_it_and_runs_the_command() {
    let mut window = window();
    window.right_click(PLACE);

    press(&mut window, &[(Key::J, Modifiers::COMMAND)]);

    assert!(!is_open(&mut window));
    assert_eq!(window.focused(), ["m.main"]);
}

#[test]
fn menu____next_panel_by_key____closes() {
    let mut window = window();
    window.right_click(PLACE);

    press(&mut window, &[(Key::F6, Modifiers::NONE)]);

    assert!(!is_open(&mut window));
    assert_eq!(window.focused().len(), 1);
}

#[test]
fn menu____something_else_selected____closes() {
    let mut window = window();
    window.right_click(PLACE);
    assert!(is_open(&mut window));

    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("other.select").unwrap();
    window.frame(vec![]);

    assert!(!is_open(&mut window));
}

#[test]
fn menu____module_fails____closes() {
    let mut window = window();
    window.may_fail = true;
    window.right_click(PLACE);

    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("m.panic").unwrap_err();
    window.frame(vec![]);
    window.frame(vec![]);

    assert!(!is_open(&mut window));
}

#[test]
fn menu____open____shell_goes_idle() {
    let mut window = window();
    window.right_click(PLACE);
    window.wait();

    let output = window.frame(vec![]);

    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_eq!(repaint_delay, Duration::MAX);
}
