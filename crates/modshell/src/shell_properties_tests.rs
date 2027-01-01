use super::*;
use crate::properties;

/// Selects things, asks for menus, and has a page with properties.
const SELECTING: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 1,
    "requires": [{ "service": "shell.menus", "version": "^1.0" }, { "service": "shell.dialogs", "version": "^1.0" }],
    "contributes": {
        "commands": [{ "id": "m.select", "title": "Select", "panel": "m.main" }, { "id": "m.deselect", "title": "D" },
            { "id": "m.show-properties", "title": "P" }, { "id": "m.ask", "title": "A" }],
        "panels": [{ "id": "m.main", "title": "Main", "open": true }],
        "properties": [{ "id": "m.properties", "kind": "crashy.text", "title": "Own page" }] } }"#;
/// Has a page for what the other module selects.
const OTHER: &str = r#"{ "manifest_version": 1, "id": "other", "version": "1.0.0", "abi": 1,
    "contributes": { "properties": [{ "id": "other.text", "kind": "crashy.text", "title": "Other page" }] } }"#;
/// Selects things, and has no page for them.
const WITHOUT: &str = r#"{ "manifest_version": 1, "id": "without", "version": "1.0.0", "abi": 1,
    "contributes": {
        "commands": [{ "id": "without.select", "title": "Select", "panel": "without.main" }],
        "panels": [{ "id": "without.main", "title": "Without", "open": true }],
        "properties": [{ "id": "without.page", "kind": "crashy.other", "title": "Never" }] } }"#;
/// A place in the panel of `m`, with nothing there.
const PLACE: Pos2 = pos2(300.0, 300.0);

fn modules() -> ModulesDir {
    ModulesDir::new()
        .with_module_as("m", "crashy", SELECTING)
        .with_module_as("other", "crashy", OTHER)
}

/// With something selected, and the panel with properties open.
fn window_with_properties() -> Window {
    let mut window = Window::new(modules());
    window.command("m.select");
    window.choose("View", "Properties");
    window.wait();
    window
}

impl Window {
    /// The page that is shown.
    fn page(&self) -> Option<&str> {
        self.shell.panels.content(properties::PANEL)
    }
}

#[test]
fn view_menu____properties____are_there_if_a_module_has_a_page() {
    let mut with = Window::new(modules());
    with.click_text("View");
    let mut without = Window::new(ModulesDir::new().with_module("search"));
    without.click_text("View");

    assert!(with.shows("Properties"));
    assert!(without.shows("Reset layout") && !without.shows("Properties"));
}

#[test]
fn properties____opened____are_at_the_right_with_the_keyboard() {
    let window = window_with_properties();

    assert_eq!(window.tabs(), ["m.main", properties::PANEL]);
    assert_eq!(window.focused(), [properties::PANEL]);
    assert_eq!(window.page(), Some("m.properties"));
    let panel = window.shell.panels.created("m.properties").unwrap();
    assert!(panel.rect().unwrap().left() > 400.0);
}

#[test]
fn properties____nothing_to_show____say_why() {
    let mut window = Window::new(modules().with_module_as("without", "crashy", WITHOUT));
    window.choose("View", "Properties");
    assert!(window.shows("Nothing is selected."));
    assert!(!window.is_loaded("other"));

    window.command("without.select");
    assert!(!window.shows("Nothing is selected."));
    assert!(window.shell.panels.catalogue.has_selection());

    window.command("m.select");
    window.command("m.deselect");
    assert!(window.shows("Nothing is selected."));
}

#[test]
fn properties____several_pages____user_chooses_and_it_stays_so() {
    let mut window = window_with_properties();
    assert!(window.shows("Own page"));
    assert!(!window.is_loaded("other"));

    window.click_text("Other page");
    window.wait();
    assert_eq!(window.page(), Some("other.text"));
    assert!(window.is_loaded("other"));
    window.command("m.deselect");
    assert!(!window.shows("Other page"));
    window.command("m.select");
    window.wait();

    assert_eq!(window.page(), Some("other.text"));
    window.click_text("Own page");
    assert_eq!(window.page(), Some("m.properties"));
}

#[test]
fn properties____one_page____have_no_choice() {
    let modules = ModulesDir::new().with_module_as("m", "crashy", SELECTING);
    let mut window = Window::new(modules);
    window.command("m.select");

    window.choose("View", "Properties");
    window.wait();

    assert_eq!(window.page(), Some("m.properties"));
    assert!(!window.shows("Own page"));
}

#[test]
fn menu____properties_chosen____opens_them_for_what_was_clicked() {
    let mut window = Window::new(modules());
    window.command("m.select");

    window.right_click(PLACE);
    window.click_text("Properties");
    window.wait();

    assert_eq!(window.tabs(), ["m.main", properties::PANEL]);
    assert_eq!(window.focused(), [properties::PANEL]);
    assert_eq!(window.page(), Some("m.properties"));
    // The menu also opens there, since the page belongs to the module that has made the selection.
    window.key(Key::F10, Modifiers::SHIFT);
    window.frame(vec![]);
    assert!(window.shell.selection_menu.is_some());
}

#[test]
fn page____module_wants_it____is_chosen() {
    let mut window = window_with_properties();
    window.click_text("Other page");
    window.close_tab("Properties");
    assert_eq!(window.tabs(), ["m.main"]);

    window.command("m.show-properties");
    window.wait();

    assert_eq!(window.page(), Some("m.properties"));
    assert_eq!(window.focused(), [properties::PANEL]);
}

#[test]
fn page____panics____others_can_be_chosen() {
    let mut window = window_with_properties();
    window.click_text("Other page");
    window.wait();
    window.may_fail = true;
    let panel = window.shell.panels.created("other.text").unwrap();
    let crash = panel.rect().unwrap().min;

    // The text above the button has two or three lines in such a narrow panel.
    for down in [20.0, 35.0, 50.0, 65.0, 80.0, 95.0] {
        window.click(crash + vec2(30.0, down));
    }
    window.wait();
    assert!(window.shows("This panel stopped working"));
    window.click_text("Own page");
    window.wait();

    assert!(!window.shows("This panel stopped working"));
    assert_eq!(window.page(), Some("m.properties"));
    assert_eq!(window.tabs(), ["m.main", properties::PANEL]);
}

#[test]
fn f6____properties____are_a_stop_only_with_a_page() {
    let mut window = window_with_properties();
    let stops = |window: &mut Window| {
        let stops = [(); 3].map(|()| {
            window.key(Key::F6, Modifiers::NONE);
            window.wait();
            window.shell.focused(&window.ctx).unwrap_or_default()
        });
        stops.to_vec()
    };

    assert_eq!(stops(&mut window), ["", "m.main", properties::PANEL]);
    window.command("m.deselect");
    window.wait();
    window.click(PLACE);

    assert_eq!(stops(&mut window), ["", "m.main", ""]);
}

#[test]
fn restart____properties_were_open____are_there_unless_no_module_has_a_page() {
    let dir = TempDir::new().unwrap();
    let state = Some(StateDir::new(dir.path()));
    let mut window = Window::with_state(modules(), state.clone());
    window.choose("View", "Properties");
    window.command("m.select");

    let mut window = window.restart();
    assert_eq!(window.tabs(), ["m.main", properties::PANEL]);
    assert!(window.shows("Nothing is selected."));
    window.command("m.select");
    window.wait();
    assert_eq!(window.page(), Some("m.properties"));
    window.shell.on_exit(None);

    let window = Window::with_state(ModulesDir::new().with_module("search"), state);
    assert!(window.tabs().is_empty(), "{:?}", window.tabs());
}

#[test]
fn minimize____properties____come_back_with_their_name() {
    let mut window = window_with_properties();

    window.choose("View", "Minimize");
    assert_eq!(window.tabs(), ["m.main"]);
    window.click_text("Properties");
    window.wait();

    assert_eq!(window.tabs(), ["m.main", properties::PANEL]);
    assert_eq!(window.focused(), [properties::PANEL]);
}

#[test]
fn question____of_the_module_whose_page_has_the_focus____takes_it() {
    let mut window = window_with_properties();
    assert_eq!(window.focused(), [properties::PANEL]);

    window.command("m.ask");
    window.wait();

    assert!(window.focused().is_empty());
}

#[test]
fn search_commands____properties____opens_them() {
    let mut window = Window::new(modules());

    window.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
    window.type_text("properties");
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();

    assert!(window.tabs().contains(&properties::PANEL));
}

#[test]
fn properties____open____shell_goes_idle() {
    let mut window = window_with_properties();

    let output = window.frame(vec![]);

    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_eq!(repaint_delay, Duration::MAX);
}

#[test]
fn problems____page_is_slow____names_the_page() {
    let mut window = window_with_properties();

    window.shell.slow_frame = Duration::ZERO;
    for _ in 0..40 {
        window.frame(vec![Event::PointerMoved(pos2(700.0, 300.0))]);
        window.frame(vec![Event::PointerMoved(pos2(702.0, 300.0))]);
    }

    let problems = window.shell.problems(&window.ctx).join("\n");
    assert!(
        problems.contains("\"Properties\" (m.properties)"),
        "{problems}"
    );
}
