use super::*;

/// The title of the item that ends the program.
const EXIT: &str = if cfg!(target_os = "macos") {
    "Quit"
} else {
    "Exit"
};
/// The key that closes a tab, together with Ctrl or Command.
const CLOSE: Key = if cfg!(target_os = "macos") {
    Key::W
} else {
    Key::F4
};

/// With the note `first` in a tab of its own, which is in front and has the focus.
fn window_with_open_note() -> Window {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");
    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert_eq!(window.focused(), [FIRST]);
    window
}

/// Whether the shell has asked its window to close.
fn wants_to_close(window: &Window) -> bool {
    window.commands.contains(&ViewportCommand::Close)
}

#[test]
fn close____by_key____closes_the_tab_and_typing_goes_on_in_the_next() {
    let mut window = window_with_open_note();

    window.key(CLOSE, Modifiers::COMMAND);
    window.frame(vec![]);
    window.type_text("!");

    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("first!"));
}

#[test]
fn close____by_menu____asks_about_changes() {
    let mut window = window_with_modified_note(None);

    window.click_text("File");
    window.click_text("Close");

    assert!(window.shows("Save the changes?"));
    window.click_text("Discard");
    assert_eq!(window.tabs(), ["notes.main"]);
    assert!(!wants_to_close(&window));
}

#[test]
fn close____another_tab_clicked____closes_that_one() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.click_text("Search");
    assert!(window.focused().is_empty());

    window.key(CLOSE, Modifiers::COMMAND);
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main"]);
}

#[test]
fn close____options_are_used____closes_no_tab() {
    let mut window = window_with_open_note();
    window.key(Key::Comma, Modifiers::COMMAND);
    window.frame(vec![]);

    window.key(CLOSE, Modifiers::COMMAND);
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main", FIRST]);
}

#[test]
fn close____no_tab_left____is_disabled() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.frame(vec![]);
    let can_close = |window: &Window| {
        let catalogue = &window.shell.panels.catalogue;
        let possible = window.shell.possible(None);
        possible.can_run(catalogue, &Action::CloseTab)
    };
    // Nobody has clicked it yet, but it is the only one.
    assert!(can_close(&window));

    window.key(CLOSE, Modifiers::COMMAND);
    window.frame(vec![]);

    assert!(window.tabs().is_empty());
    assert!(!can_close(&window));
}

#[test]
fn exit____by_key_and_by_menu____closes_the_window() {
    let mut window = window_with_open_note();
    assert!(!wants_to_close(&window));

    window.key(Key::Q, Modifiers::COMMAND);

    assert!(wants_to_close(&window));
    window.commands.clear();
    window.click_text("File");
    window.click_text(EXIT);
    assert!(wants_to_close(&window));
    // That is what the window answers.
    assert!(!window.close());
}

#[test]
fn exit____changes_not_saved____asks_like_the_button_of_the_window() {
    let mut window = window_with_modified_note(None);
    window.key(Key::Q, Modifiers::COMMAND);

    let stays_open = window.close();
    window.frame(vec![]);

    assert!(stays_open);
    assert!(window.shows("They are lost if the program closes without saving."));
}
