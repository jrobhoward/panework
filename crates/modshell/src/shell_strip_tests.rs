use super::*;

impl Window {
    /// Clicks on the triangle beside the tab.
    fn minimize(&mut self, panel_id: &str) {
        let tab = self.shell.dock.find_tab_from(|id| id == panel_id).unwrap();
        let leaf = self.shell.dock.leaf(tab.node_path()).unwrap();
        self.click(leaf.rect().min + vec2(12.0, 12.0));
        self.frame(vec![]);
    }

    /// Clicks with the right button on a text.
    fn open_menu_of(&mut self, text: &str) {
        let pos = self.place(text);
        let secondary = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for event in [Event::PointerMoved(pos), secondary(true), secondary(false)] {
            self.frame(vec![event]);
        }
        self.frame(vec![]);
    }

    /// IDs of the panels in the strip.
    fn minimized(&self) -> Vec<&str> {
        self.shell.strip.panels().map(String::as_str).collect()
    }
}

#[test]
fn minimize____floating_panel____waits_in_the_strip_and_comes_back() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));
    let before = floating(&mut window);
    window.command("search.open");
    window.type_text("kept");

    window.minimize("search.results");

    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(window.minimized(), ["search.results"]);
    window.click_text("Search");
    window.wait();
    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    assert!(window.minimized().is_empty());
    assert_eq!(floating(&mut window), before);
    // It has the keyboard, and what was typed is still there.
    assert_eq!(window.focused(), ["search.results"]);
    assert_eq!(window.text().as_deref(), Some("kept"));
}

#[test]
fn minimize____floating_panel____shell_goes_idle() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));

    window.minimize("search.results");
    window.time += SAVE_DELAY;
    window.wait();

    let output = window.frame(vec![]);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_eq!(repaint_delay, Duration::MAX);
}

#[test]
fn minimize____window_with_several_panels____comes_back_as_it_was() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));
    window.click(EDITOR);
    window.type_text("a");
    window.command("notes.open");
    window.command("notes.new");
    window.type_text("b");
    window.command("notes.open");
    let find = |window: &Window, panel: &str| {
        let dock = &window.shell.dock;
        dock.find_tab_from(|id| id == panel).unwrap()
    };
    // One copy behind the search, and one below it.
    let search = find(&window, "search.results").node_path();
    let copy = find(&window, "notes.note#1");
    window
        .shell
        .dock
        .move_tab(copy, (search, TabInsert::Append));
    let search = find(&window, "search.results").node_path();
    let copy = find(&window, "notes.note#2");
    let below = TabInsert::Split(Split::Below);
    window.shell.dock.move_tab(copy, (search, below));
    window.wait();
    window.shell.save();
    let layout = |window: &Window| {
        let state = window.shell.state.as_ref().unwrap();
        let layout = state.read(LAYOUT_FILE).unwrap().unwrap();
        let mut layout: serde_json::Value = serde_json::from_slice(&layout).unwrap();
        layout["windows"].take()
    };
    let before = layout(&window);

    window.minimize("notes.note#2");

    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(
        window.minimized(),
        ["search.results", "notes.note#1", "notes.note#2"]
    );
    window.click_text("Search");
    window.wait();
    window.shell.save();
    // The search is in front now.
    let mut expected = before.clone();
    expected[0]["area"]["split"]["parts"][0]["tabs"]["active"] = 0.into();
    assert_eq!(layout(&window), expected);
}

#[test]
fn restart____panel_was_minimized____still_is_and_loads_nothing() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));
    let before = floating(&mut window);
    window.minimize("search.results");

    let mut window = window.restart();
    window.size = vec2(1600.0, 1100.0);
    window.wait();

    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(window.minimized(), ["search.results"]);
    assert!(!window.is_loaded("modshell.search"));
    window.click_text("Search");
    window.wait();
    assert_eq!(floating(&mut window), before);
}

#[test]
fn command____its_panel_is_minimized____brings_it_back() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));
    let before = floating(&mut window);
    window.minimize("search.results");

    window.command("search.open");
    window.wait();

    assert!(window.minimized().is_empty());
    assert_eq!(floating(&mut window), before);
    assert_eq!(window.focused(), ["search.results"]);
}

/// With a modified copy of a note that is minimized.
fn window_with_minimized_note(state: StateDir) -> Window {
    let mut window = Window::with_state(ModulesDir::new().with_module("notes"), Some(state));
    window.size = vec2(1600.0, 1100.0);
    window.click(EDITOR);
    window.type_text("a");
    window.command("notes.open");
    window.type_text("b");
    let dock = &mut window.shell.dock;
    let tab = dock.find_tab_from(|id| id == "notes.note#1").unwrap();
    dock.detach_tab(
        tab,
        Rect::from_min_size(pos2(900.0, 500.0), vec2(600.0, 500.0)),
    );
    window.wait();
    window.minimize("notes.note#1");
    assert_eq!(window.minimized(), ["notes.note#1"]);
    window
}

#[test]
fn close_window____minimized_panel_is_modified____asks() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_minimized_note(StateDir::new(dir.path()));
    let title = window.shell.panels.catalogue.panel_title("notes.note#1");
    assert!(window.shows(&format!("{title} *")));

    let stays = window.close();

    assert!(stays);
    assert!(window.shows("Save the changes?"));
}

#[test]
fn reset_layout____minimized_panel_is_modified____is_docked_again() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_minimized_note(StateDir::new(dir.path()));

    window.click_text("View");
    window.click_text("Reset layout");
    window.wait();

    assert!(window.minimized().is_empty());
    assert_eq!(window.tabs(), ["notes.main", "notes.note#1"]);
    assert!(
        window
            .shell
            .dock
            .iter_all_tabs()
            .all(|(path, _)| path.surface.is_main())
    );
}

/// The notes with the search below them, both docked.
fn window_with_docked_panels(state: StateDir) -> Window {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(state));
    window.size = vec2(1600.0, 1100.0);
    window.command("search.open");
    window.wait();
    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    window
}

/// The places of all tab areas.
fn places(window: &Window) -> Vec<Rect> {
    let leaves = window.shell.dock.iter_leaves();
    leaves.map(|(_, leaf)| leaf.rect()).collect()
}

#[test]
fn minimize____docked_panels____come_back_in_the_order_they_went() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_docked_panels(StateDir::new(dir.path()));
    let before = places(&window);
    assert_eq!(before.len(), 2);

    window.minimize("notes.main");
    window.minimize("search.results");

    assert!(window.tabs().is_empty());
    assert_eq!(window.minimized(), ["notes.main", "search.results"]);
    assert!(window.shows("All panels are minimized. A click on a name below brings one back."));
    window.click_text("Notes");
    window.wait();
    window.click_text("Search");
    window.wait();
    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    assert_eq!(places(&window), before);
}

#[test]
fn restart____docked_panel_was_minimized____comes_back_to_its_place() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_docked_panels(StateDir::new(dir.path()));
    let before = places(&window);
    window.minimize("notes.main");

    let mut window = window.restart();
    window.size = vec2(1600.0, 1100.0);
    window.wait();

    // It is open from the start, by its manifest, but not in this layout.
    assert_eq!(window.tabs(), ["search.results"]);
    window.click_text("Notes");
    window.wait();
    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    assert_eq!(places(&window), before);
}

#[test]
fn minimize____neighbour_was_closed____goes_where_its_manifest_wants_it() {
    let dir = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.size = vec2(1600.0, 1100.0);
    window.click(EDITOR);
    window.type_text("a");
    window.command("search.open");
    window.minimize("search.results");
    window.command("notes.open");
    // The copy is open instead of the panel that was beside the search.
    window.close_tab("Notes");
    assert_eq!(window.tabs(), ["notes.note#1"]);

    window.click_text("Search");
    window.wait();

    assert_eq!(window.tabs(), ["notes.note#1", "search.results"]);
    assert_eq!(places(&window).len(), 2);
}

#[test]
fn minimize____by_keyboard____and_back() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_docked_panels(StateDir::new(dir.path()));
    window.type_text("kept");

    window.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
    window.type_text("minimize");
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();

    assert_eq!(window.minimized(), ["search.results"]);
    window.key(Key::F6, Modifiers::NONE);
    assert_eq!(window.focused(), ["notes.main"]);
    window.key(Key::F6, Modifiers::NONE);
    assert!(window.focused().is_empty());
    let button = window.place("Search");
    let is_there = |window: &Window| {
        let ctx = &window.ctx;
        let id = ctx.memory(|memory| memory.focused());
        let response = id.and_then(|id| ctx.read_response(id));
        response.is_some_and(|response| response.rect.contains(button))
    };
    let mut steps = 0;
    while !is_there(&window) {
        window.key(Key::Tab, Modifiers::NONE);
        steps += 1;
        assert!(steps < 30, "Tab should lead to the strip");
    }
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();
    assert!(window.minimized().is_empty());
    assert_eq!(window.focused(), ["search.results"]);
    assert_eq!(window.text().as_deref(), Some("kept"));
}

#[test]
fn minimize____no_panel_has_the_keyboard____is_disabled() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.frame(vec![]);

    window.choose("View", "Minimize");

    assert!(window.minimized().is_empty());
    window.click(EDITOR);
    window.frame(vec![]);
    window.choose("View", "Minimize");
    window.wait();
    assert_eq!(window.minimized(), ["notes.main"]);
}

#[test]
fn minimize____in_the_menu_of_the_tab____waits_in_the_strip() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_docked_panels(StateDir::new(dir.path()));
    window.open_menu_of("Notes");
    window.click_text("Minimize");
    window.wait();

    assert_eq!(window.minimized(), ["notes.main"]);
    assert_eq!(window.tabs(), ["search.results"]);
}

#[test]
fn close____minimized_panel____is_closed_without_coming_back() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_docked_panels(StateDir::new(dir.path()));
    window.minimize("search.results");
    window.minimize("notes.main");

    window.open_menu_of("Search");
    window.click_text("Close");
    window.close_tab("Notes");
    window.wait();

    assert!(window.minimized().is_empty());
    assert!(window.tabs().is_empty());
}

#[test]
fn close____minimized_copy_is_modified____comes_back_and_asks() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_minimized_note(StateDir::new(dir.path()));
    let title = window.shell.panels.title_with_mark("notes.note#1");

    window.open_menu_of(&title);
    window.click_text("Close");
    window.wait();

    assert!(window.shows("Save the changes?"));
    assert_eq!(window.tabs(), ["notes.main", "notes.note#1"]);
    window.click_text("Discard");
    window.wait();
    assert_eq!(window.tabs(), ["notes.main"]);
    assert!(window.minimized().is_empty());
}
