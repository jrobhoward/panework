use super::*;

impl Window {
    /// What would be saved now, without what does not concern the places.
    fn arrangement(&self) -> serde_json::Value {
        let layout = self.shell.layout().encode().unwrap();
        let layout: serde_json::Value = serde_json::from_slice(&layout).unwrap();
        ["main", "windows", "minimized"]
            .map(|part| layout[part].clone())
            .into()
    }

    fn save_as(&mut self, name: &str) {
        self.manage_layouts();
        self.key(Key::A, Modifiers::COMMAND);
        self.type_text(name);
        self.key(Key::Enter, Modifiers::NONE);
        self.click_text("Close");
        self.wait();
    }

    /// Opens the window with all layouts from the keyboard.
    fn manage_layouts(&mut self) {
        self.find("manage layouts");
    }

    /// Runs what the search for commands finds first.
    fn find(&mut self, query: &str) {
        self.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
        self.type_text(query);
        self.key(Key::Enter, Modifiers::NONE);
        self.wait();
    }

    /// The layouts that are saved in the file.
    fn saved_layouts(&self) -> Vec<String> {
        let state = self.shell.state.as_ref().unwrap();
        let layouts = state.read(LAYOUTS_FILE).unwrap().unwrap();
        let layouts = Layouts::decode(&layouts).unwrap();
        layouts.names().map(str::to_owned).collect()
    }
}

/// With two notes in tabs of their own, and a layout for each: "One" and "Two". "Two" is used.
fn window_with_two_layouts(state: StateDir) -> Window {
    let mut window = Window::with_state(ModulesDir::new().with_module("notes"), Some(state));
    window.size = vec2(1600.0, 1100.0);
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");
    window.save_as("One");
    window.command("notes.new");
    window.type_text("second");
    window.command("notes.open");
    assert_eq!(window.tabs(), ["notes.main", FIRST, SECOND]);
    window.close_tab("first");
    window.save_as("Two");
    assert_eq!(window.tabs(), ["notes.main", SECOND]);
    window
}

const SECOND: &str = "notes.note#2";

#[test]
fn use_layout____panels_moved_and_minimized____are_where_they_were() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));
    let before = window.arrangement();
    window.save_as("Night");
    let main = window
        .shell
        .dock
        .find_tab_from(|id| id == "notes.main")
        .unwrap();
    window.shell.dock.detach_tab(
        main,
        Rect::from_min_size(pos2(50.0, 60.0), vec2(400.0, 300.0)),
    );
    window.wait();
    let tab = window
        .shell
        .dock
        .find_tab_from(|id| id == "search.results")
        .unwrap();
    let frame = window.shell.window_frame;
    assert!(
        window
            .shell
            .strip
            .minimize(&mut window.shell.dock, tab.node_path(), frame)
    );
    window.wait();
    assert_ne!(window.arrangement(), before);

    window.click_text("View");
    window.click_text("Layouts");
    window.click_text("Night");
    window.wait();

    assert_eq!(window.arrangement(), before);
    // Also after a frame that says where the windows really are.
    window.click_text("Notes");
    assert_eq!(window.arrangement(), before);
}

#[test]
fn use_layout____copies_in_different_ones____come_and_go_with_their_content() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_two_layouts(StateDir::new(dir.path()));

    window.find("one");

    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert!(window.shell.strip.panels().next().is_none());
    // A new copy does not get the number of the hidden one.
    window.command("notes.new");
    window.type_text("third");
    window.command("notes.open");
    assert_eq!(window.tabs(), ["notes.main", FIRST, "notes.note#3"]);
    window.find("two");
    assert_eq!(window.tabs(), ["notes.main", SECOND]);
    assert!(window.shows("second"));
    // It is in no layout, so it can't be hidden.
    let minimized: Vec<_> = window.shell.strip.panels().collect();
    assert_eq!(minimized, ["notes.note#3"]);
}

#[test]
fn restart____copy_is_hidden____has_its_title_and_content_when_it_comes_back() {
    let dir = TempDir::new().unwrap();
    let window = window_with_two_layouts(StateDir::new(dir.path()));

    let mut window = window.restart();
    window.wait();

    assert_eq!(window.tabs(), ["notes.main", SECOND]);
    window.find("one");
    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert!(window.shows("first"));
    window.click_text("first");
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("first"));
}

#[test]
fn restart____starts_with_a_layout____uses_it_and_its_size() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    let mut window = window_with_two_layouts(state.clone());
    window.manage_layouts();
    window.click_text("The last arrangement");
    let choices = window.texts();
    let (_, choice) = choices.iter().rfind(|(text, _)| text == "One").unwrap();
    window.click(choice.center());
    window.click_text("Close");
    window.size = vec2(900.0, 700.0);
    window.wait();

    let mut window = window.restart();
    window.size = vec2(1600.0, 1100.0);
    window.wait();

    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    let viewport = window_size(&state).apply(egui::ViewportBuilder::default());
    assert_eq!(viewport.inner_size, Some(vec2(1600.0, 1100.0)));
    // And as it was left again.
    window.find("two");
    window.shell.layouts.set_start(None);
    window.shell.save_layouts().unwrap();
    assert_eq!(window.restart().tabs(), ["notes.main", SECOND]);
}

#[test]
fn restart____new_module____its_panel_opens_beside_the_layout() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    let modules = ModulesDir::new().with_module("search");
    let mut window = Window::with_state(modules, Some(state.clone()));
    window.frame(vec![]);
    window.save_as("Empty");
    window.shell.layouts.set_start(Some("Empty".to_owned()));
    window.shell.save_layouts().unwrap();
    window.shell.on_exit(None);

    let modules = ModulesDir::new().with_module("search").with_module("notes");
    let window = Window::with_state(modules, Some(state));

    assert_eq!(window.tabs(), ["notes.main"]);
}

#[test]
fn close_tab____copy_is_in_a_layout____comes_back_with_it() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_two_layouts(StateDir::new(dir.path()));
    window.close_tab("second");
    window.wait();
    assert_eq!(window.tabs(), ["notes.main"]);

    window.find("two");

    assert_eq!(window.tabs(), ["notes.main", SECOND]);
    assert!(window.shows("second"));
}

#[test]
fn replace____copy_was_closed____is_closed_for_good() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_two_layouts(StateDir::new(dir.path()));
    window.close_tab("second");

    window.save_as("Two");

    assert_eq!(window.saved_layouts(), ["One", "Two"]);
    assert!(window.shell.strip.panels().next().is_none());
    // Its number is free again.
    window.command("notes.new");
    window.type_text("third");
    window.command("notes.open");
    assert_eq!(window.tabs(), ["notes.main", SECOND]);
}

#[test]
fn delete____copy_is_only_there____waits_in_the_strip() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_two_layouts(StateDir::new(dir.path()));
    window.find("one");
    window.find("two");

    window.manage_layouts();
    window.click_text("Delete");
    assert_eq!(window.saved_layouts(), ["One", "Two"]);
    window.click_text("Really delete");
    window.click_text("Close");
    window.wait();

    assert_eq!(window.saved_layouts(), ["Two"]);
    let minimized: Vec<_> = window.shell.strip.panels().collect();
    assert_eq!(minimized, [FIRST]);
    window.click_text("View");
    window.click_text("Layouts");
    assert!(window.shows("Two") && !window.shows("One"));
}

#[test]
fn use_layout____panel_is_modified____waits_in_the_strip_with_its_mark() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_two_layouts(StateDir::new(dir.path()));
    window.find("one");
    window.click(EDITOR);
    window.key(Key::End, Modifiers::COMMAND);
    window.type_text("!");
    assert!(window.shows("first! *"));

    window.find("two");

    let minimized: Vec<_> = window.shell.strip.panels().collect();
    assert_eq!(minimized, [FIRST]);
    assert!(window.shows("first! *"));
    // Its changes are lost if it closes, and so it is gone from its layout too.
    window.close_tab("first! *");
    window.wait();
    window.click_text("Discard");
    window.wait();
    assert!(!window.shell.layouts.contain(FIRST));
    assert_eq!(window.tabs(), ["notes.main", SECOND]);
}

#[test]
fn manage_layouts____open____nothing_else_can_be_used() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_two_layouts(StateDir::new(dir.path()));
    window.manage_layouts();
    // The name of the one that is used is suggested.
    assert!(window.shows("Replace"));

    window.key(Key::N, Modifiers::COMMAND);
    window.type_text(" b");
    assert!(window.shows("Save"));
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();

    assert!(!window.shows("Save"));
    assert_eq!(window.saved_layouts(), ["One", "Two"]);
    assert_eq!(window.focused(), [SECOND]);
}

#[test]
fn restart____saved_layouts_are_damaged____starts_as_it_was_left() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    let mut window = window_with_two_layouts(state.clone());
    window.shell.on_exit(None);
    state.write(LAYOUTS_FILE, b"junk").unwrap();

    let window = Window::with_state(window.modules, Some(state.clone()));

    assert_eq!(window.tabs(), ["notes.main", SECOND]);
    assert_eq!(window.shell.layouts, Layouts::default());
    // It was set aside.
    assert_eq!(state.read(LAYOUTS_FILE).unwrap(), None);
}
