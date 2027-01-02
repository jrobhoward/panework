use super::*;

const ITEMS: [&str; 4] = ["Cut", "Copy", "Paste", "Select all"];

/// With `one two` typed at this place.
fn window(field: Pos2) -> Window {
    let mut window = Window::with_both_modules();
    window.click(field);
    window.type_text("one two");
    window
}

/// Chooses an item in the menu Edit.
fn choose(window: &mut Window, item: &str) {
    window.click_text("Edit");
    window.click_text(item);
    for _ in 0..3 {
        window.frame(vec![]);
    }
}

fn can_run(window: &Window, command: TextCommand) -> bool {
    let possible = window.shell.possible(window.shell.current().as_deref());
    possible.can_run(&window.shell.panels.catalogue, &Action::Text(command))
}

#[rstest]
#[case::egui_038(EDITOR)]
#[case::egui_035(SEARCH)]
fn edit_menu____each_item____works_in_the_text_field(#[case] field: Pos2) {
    let mut window = window(field);

    choose(&mut window, "Select all");
    choose(&mut window, "Copy");
    assert_eq!(window.clipboard, "one two");
    window.type_text("three");
    choose(&mut window, "Paste");
    assert_eq!(window.text().as_deref(), Some("threeone two"));
    choose(&mut window, "Select all");
    choose(&mut window, "Cut");

    assert_eq!(window.clipboard, "threeone two");
    window.type_text("four");
    assert_eq!(window.text().as_deref(), Some("four"));
}

#[rstest]
#[case::egui_038(EDITOR)]
#[case::egui_035(SEARCH)]
fn right_click____text_selected____copies_it(#[case] field: Pos2) {
    let mut window = window(field);
    window.key(Key::A, Modifiers::COMMAND);

    window.right_click(field);
    for item in ITEMS {
        assert!(window.shows(item), "{item} should be in the menu");
    }
    window.click_text("Copy");
    window.frame(vec![]);

    assert_eq!(window.clipboard, "one two");
    assert!(!window.shows("Select all"));
    // It is still selected.
    window.type_text("three");
    assert_eq!(window.text().as_deref(), Some("three"));
}

#[rstest]
#[case::egui_038(EDITOR)]
#[case::egui_035(SEARCH)]
fn right_click____field_not_used_before____pastes_there(#[case] field: Pos2) {
    let mut window = Window::with_both_modules();
    window.frame(vec![]);
    window.clipboard = "one".to_owned();

    window.right_click(field);
    window.click_text("Paste");
    window.frame(vec![]);
    window.frame(vec![]);

    assert_eq!(window.text().as_deref(), Some("one"));
}

#[test]
fn right_click____by_keyboard____leads_through_the_menu_and_back() {
    let mut window = window(EDITOR);
    window.right_click(EDITOR);

    press(&mut window, &[Key::Escape]);
    assert!(!window.shows("Select all"));
    window.type_text("!");
    window.right_click(EDITOR);
    press(&mut window, &[Key::ArrowDown, Key::ArrowUp, Key::Enter]);
    window.type_text("gone");

    // The last item is "Select all".
    assert_eq!(window.text().as_deref(), Some("gone"));
}

#[test]
fn right_click____on_a_note____has_the_menu_of_the_module() {
    let mut window = window(EDITOR);
    let note = pos2(40.0, 90.0);

    window.right_click(note);

    assert!(window.shows("Delete note"));
    assert!(!window.shows("Select all"));
}

#[test]
fn edit_menu____no_text_field____can_only_copy() {
    let mut window = Window::new(ModulesDir::new().with_module("crashy"));
    window.shell.open_tab("crashy.main".to_owned());
    window.frame(vec![]);
    window.click(PLACE);
    let can_run = |window: &Window| TextCommand::ALL.map(|command| can_run(window, command));
    let focused = window.focused().len();

    assert_eq!(focused, 1);
    assert_eq!(can_run(&window), [false, true, false, false]);
}

#[test]
fn edit_menu____no_panel____can_do_nothing() {
    let mut window = Window::new(ModulesDir::new());

    window.frame(vec![]);

    let can_run = TextCommand::ALL.map(|command| can_run(&window, command));
    assert_eq!(can_run, [false; 4]);
}

/// In the panel of `crashy`, with nothing there.
const PLACE: Pos2 = pos2(700.0, 540.0);
