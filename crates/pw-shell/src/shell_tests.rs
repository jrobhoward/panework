#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use egui::epaint::text::MissingGlyphPolicy;
use egui::{
    Event, FullOutput, KeyboardShortcut, PointerButton, Pos2, RawInput, Rect, Shape, TextStyle,
    Vec2, ViewportEvent, ViewportId, pos2, vec2,
};
use egui_dock::{NodePath, TabInsert, TabPath};
use pw_host::{DialogChoice, Trust, Usage};
use pw_testing::{
    ModuleLibrary, ModulesDir, bundle_builder, button, click, copied, dropped_file, hovered_file,
    key, meshes, secondary_button, wheel,
};

use rstest::rstest;
use tempfile::TempDir;

use super::*;

/// In the editor of the notes module, in the upper panel.
const EDITOR: Pos2 = pos2(500.0, 150.0);
/// In the lower panel's text field, on the module with the other egui version.
const SEARCH: Pos2 = pos2(300.0, 426.0);

/// How long the tests wait for something that has to come. Only slow computers need much of it.
const PATIENCE: Duration = Duration::from_secs(60);

/// Height of the menu bar.
const MENU_BAR: f32 = 24.0;

/// Where the panels meet: both share what the menu bar and the status bar leave of the window.
fn split_height() -> f32 {
    MENU_BAR + (600.0 - MENU_BAR - status_bar::HEIGHT) * ABOVE_BOTTOM
}

/// Panels that modules close.
#[path = "shell_close_tests.rs"]
mod close_tests;
/// The window with texts for the user.
#[path = "shell_documentation_tests.rs"]
mod documentation_tests;
/// Entries in the menus that every program has.
#[path = "shell_entries_tests.rs"]
mod entries_tests;
/// Files that modules open.
#[path = "shell_files_tests.rs"]
mod files_tests;
/// Keys that panels take for themselves.
#[path = "shell_keys_tests.rs"]
mod keys_tests;
/// Layouts with names.
#[path = "shell_layouts_tests.rs"]
mod layouts_tests;
/// Links to web pages.
#[path = "shell_links_tests.rs"]
mod links_tests;
/// Menus for what is selected.
#[path = "shell_menu_tests.rs"]
mod menu_tests;
/// Modules that are not used.
#[path = "shell_modules_tests.rs"]
mod modules_tests;
/// The panel with properties.
#[path = "shell_properties_tests.rs"]
mod properties_tests;
/// Panels that are minimized.
#[path = "shell_strip_tests.rs"]
mod strip_tests;
/// Cut, Copy, Paste and Select all in menus.
#[path = "shell_text_tests.rs"]
mod text_tests;

/// The shell without a window.
struct Window {
    ctx: Context,
    shell: Shell,
    time: f64,
    /// The size of the window, in points.
    size: Vec2,
    /// Whether modules fail on purpose.
    may_fail: bool,
    /// What the shell has asked of its window so far.
    commands: Vec<ViewportCommand>,
    /// Whether the window has the whole screen.
    full_screen: bool,
    /// What was copied last.
    clipboard: String,
    /// Whether that comes with the next frame, since the shell has asked for it.
    pastes: bool,
    modules: ModulesDir,
}

/// The program with all modules, also those for tests.
fn program() -> Program {
    Program {
        off: BTreeSet::new(),
        ..Program::default()
    }
}

impl Window {
    fn new(modules: ModulesDir) -> Self {
        Self::with_state(modules, None)
    }

    fn with_state(modules: ModulesDir, state: Option<StateDir>) -> Self {
        let choices = state
            .as_ref()
            .map(|state| module_choices(state, &program()));
        Self::with_choices(modules, state, &choices.unwrap_or_default())
    }

    fn with_choices(modules: ModulesDir, state: Option<StateDir>, choices: &Choices) -> Self {
        let ctx = Context::default();
        // So that tests fail when the shell shows a character that the font lacks.
        ctx.set_missing_glyph_policy(MissingGlyphPolicy::Panic);
        let (dir, trust) = (modules.path(), Trust::Anyone);
        let catalogue = Catalogue::scan_chosen(&ctx, dir, trust, state.clone(), choices);
        let mut shell = Shell::new(&ctx, catalogue, state, program());
        // Tests must not depend on how busy the computer is.
        shell.slow_frame = Duration::MAX;
        Self {
            shell,
            ctx,
            time: 0.0,
            size: vec2(800.0, 600.0),
            may_fail: false,
            commands: Vec::new(),
            full_screen: false,
            clipboard: String::new(),
            pastes: false,
            modules,
        }
    }

    /// Saves everything and starts again with the same modules.
    fn restart(mut self) -> Self {
        self.shell.on_exit(None);
        let state = self.shell.state.clone();
        Self::with_state(self.modules, state)
    }

    /// The same, but without some modules.
    fn restart_with(mut self, choices: &Choices) -> Self {
        self.shell.on_exit(None);
        let state = self.shell.state.clone();
        Self::with_choices(self.modules, state, choices)
    }

    /// With the panels of both modules open.
    fn with_both_modules() -> Self {
        let modules = ModulesDir::new().with_module("notes").with_module("search");
        let mut window = Self::new(modules);
        window.shell.open_tab("search.results".to_owned());
        window
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.frame_with(events, vec![])
    }

    fn frame_with(
        &mut self,
        mut events: Vec<Event>,
        window_events: Vec<ViewportEvent>,
    ) -> FullOutput {
        self.time += 1.0 / 60.0;
        if mem::take(&mut self.pastes) {
            events.push(Event::Paste(self.clipboard.clone()));
        }
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            focused: true,
            events,
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
        viewport.events = window_events;
        viewport.fullscreen = Some(self.full_screen);
        let mut output = self.ctx.run_ui(input, |ui| {
            // eframe does the same, by way of `App`.
            self.shell.before_frame(ui.ctx());
            self.shell.draw(ui);
        });
        output.textures_delta.clear();
        self.commands.extend_from_slice(commands(&output));
        for command in commands(&output) {
            if let ViewportCommand::Fullscreen(full_screen) = command {
                self.full_screen = *full_screen;
            }
        }
        self.pastes = commands(&output).contains(&ViewportCommand::RequestPaste);
        self.clipboard = copied(&output).unwrap_or(mem::take(&mut self.clipboard));
        let pages = self.shell.options.created();
        for (id, panel) in self.shell.panels.created.iter().chain(pages) {
            match panel {
                // This one is there to fail.
                Ok(panel) if id != "crashy.main" && !self.may_fail => {
                    assert_eq!(panel.error(), None);
                }
                Ok(_) => {}
                // Only seen if the test fails, which it may do because of this.
                Err(error) => println!("the panel {id} can't be used: {error}"),
            }
        }
        output
    }

    fn click(&mut self, pos: Pos2) {
        for event in click(pos) {
            self.frame(vec![event]);
        }
        self.frame(vec![]);
    }

    /// Clicks with the other button.
    fn right_click(&mut self, pos: Pos2) {
        for event in [
            Event::PointerMoved(pos),
            Event::PointerMoved(pos),
            secondary_button(pos, true),
            secondary_button(pos, false),
        ] {
            self.frame(vec![event]);
        }
        self.frame(vec![]);
    }

    /// Closes the tab with this title, with the middle button.
    fn close_tab(&mut self, title: &str) {
        let pos = self.place(title);
        let middle = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Middle,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for event in [
            Event::PointerMoved(pos),
            Event::PointerMoved(pos),
            middle(true),
            middle(false),
        ] {
            self.frame(vec![event]);
        }
        self.frame(vec![]);
    }

    /// The user closes the window. Returns whether it stays open.
    fn close(&mut self) -> bool {
        let output = self.frame_with(vec![], vec![ViewportEvent::Close]);
        commands(&output).contains(&ViewportCommand::CancelClose)
    }

    fn command(&mut self, command_id: &str) {
        self.shell.panels.catalogue.run_command(command_id).unwrap();
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    /// What a menu or a shortcut does.
    fn run(&mut self, action: &Action) {
        let ctx = self.ctx.clone();
        self.shell.run(&ctx, action, None);
        self.frame(vec![]);
    }

    /// Makes a note by way of the menus.
    fn new_note(&mut self) {
        for title in ["File", "New", "Note"] {
            self.click_text(title);
        }
    }

    fn key(&mut self, pressed: Key, modifiers: Modifiers) {
        self.frame(vec![
            Event::ModifiersChanged(modifiers),
            key(pressed, true, modifiers),
        ]);
        self.frame(vec![
            key(pressed, false, modifiers),
            Event::ModifiersChanged(Modifiers::NONE),
        ]);
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
    }

    /// The text of the field with the focus, by way of the clipboard.
    fn text(&mut self) -> Option<String> {
        self.key(Key::A, Modifiers::COMMAND);
        let text = copied(&self.frame(vec![Event::Copy]));
        // Leaves the text without a selection, so that typing adds to it.
        self.key(Key::End, Modifiers::COMMAND);
        self.key(Key::ArrowRight, Modifiers::NONE);
        text
    }

    /// IDs of the panels with the focus.
    fn focused(&self) -> Vec<&str> {
        let tabs = self.tabs().into_iter();
        tabs.filter(|id| self.shell.panels.has_focus(id, &self.ctx))
            .collect()
    }

    /// IDs of the open panels.
    fn tabs(&self) -> Vec<&str> {
        let tabs = self.shell.dock.iter_all_tabs();
        tabs.map(|(_, id)| id.as_str()).collect()
    }

    fn is_loaded(&self, module_id: &str) -> bool {
        self.shell.panels.catalogue.is_loaded(module_id)
    }

    /// The texts that the shell itself shows, with their places. Those of modules are meshes.
    fn texts(&mut self) -> Vec<(String, Rect)> {
        fn collect(shape: &Shape, texts: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Text(text) => {
                    let text_rect = text.visual_bounding_rect();
                    texts.push((text.galley.text().to_owned(), text_rect));
                }
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, texts)),
                _ => {}
            }
        }
        let output = self.frame(vec![]);
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
        texts
    }

    fn shows(&mut self, text: &str) -> bool {
        self.texts().iter().any(|(shown, _)| shown.contains(text))
    }

    fn click_text(&mut self, text: &str) {
        let pos = self.place(text);
        self.click(pos);
    }

    /// The middle of a text that the shell shows.
    fn place(&mut self, text: &str) -> Pos2 {
        let texts = self.texts();
        let found = texts.iter().find(|(shown, _)| shown == text);
        let Some((_, rect)) = found else {
            panic!("{text:?} should be one of {texts:?}");
        };
        rect.center()
    }
}

/// What the shell asks of its window in a frame.
fn commands(output: &FullOutput) -> &[ViewportCommand] {
    &output.viewport_output[&ViewportId::ROOT].commands
}

#[test]
fn draw____no_modules____paints_background_and_goes_idle() {
    let mut window = Window::new(ModulesDir::new());

    // The first frames may ask for another one while egui settles.
    for _ in 0..3 {
        window.frame(vec![]);
    }
    let output = window.frame(vec![]);

    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert!(!output.shapes.is_empty());
    assert_eq!(repaint_delay, Duration::MAX);
}

#[test]
fn draw____library_broken____shows_error_beside_working_module() {
    let manifest = r#"{ "manifest_version": 1, "id": "broken", "version": "1.0.0", "abi": 2,
        "contributes": { "panels": [
            { "id": "broken.main", "title": "Broken", "dock": "bottom", "open": true }
        ] } }"#;
    let modules = ModulesDir::new().with_module("notes");
    let mut window = Window::new(modules.with_broken_library("broken", manifest));

    window.click(EDITOR);
    window.type_text("still works");

    assert!(window.shows("could not load the module"));
    assert!(window.shows("Problems (1)"));
    assert_eq!(window.text().as_deref(), Some("still works"));
}

#[test]
fn start____modules_found____loads_only_the_open_panel() {
    let modules = ModulesDir::new().with_module("notes").with_module("search");

    let mut window = Window::new(modules);
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main"]);
    assert!(window.is_loaded("pw.notes"));
    assert!(!window.is_loaded("pw.search"));
    assert!(window.shows("Edit"));
}

#[test]
fn start____bundle_removed____its_menus_and_panels_are_gone() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));

    window.click_text("View");

    let texts = window.texts();
    let shown: Vec<&str> = texts.iter().map(|(text, _)| text.as_str()).collect();
    assert!(
        shown.contains(&"File") && shown.contains(&"Notes"),
        "{shown:?}"
    );
    assert!(!shown.contains(&"Search"), "{shown:?}");
    // Closes that menu first.
    window.key(Key::Escape, Modifiers::NONE);
    window.click_text("Edit");
    assert!(window.shows("Find") && !window.shows("Search notes"));
}

#[test]
fn menu____command_with_panel____loads_module_and_focuses_field() {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::new(modules);

    window.click_text("Edit");
    assert!(!window.is_loaded("pw.search"));
    window.click_text("Search notes");
    window.type_text("kaffe");

    assert!(window.is_loaded("pw.search"));
    assert_eq!(window.focused(), ["search.results"]);
    assert_eq!(window.text().as_deref(), Some("kaffe"));
}

#[test]
fn menu____new_note____is_typed_into_at_once() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("first");

    window.new_note();
    window.type_text("second");

    assert_eq!(window.text().as_deref(), Some("second"));
}

#[test]
fn view_menu____panel_was_closed____opens_it_as_it_was() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("kept");
    let path = window
        .shell
        .dock
        .find_tab(&"notes.main".to_owned())
        .unwrap();
    window.shell.dock.remove_tab(path);
    window.frame(vec![]);
    assert_eq!(window.tabs(), ["search.results"]);

    window.click_text("View");
    window.click_text("Notes");

    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    assert_eq!(window.text().as_deref(), Some("kept"));
}

#[test]
fn view_menu____all_panels_closed____opens_them_again() {
    let mut window = Window::with_both_modules();
    window.frame(vec![]);
    window.shell.dock.retain_tabs(|_| false);
    assert!(window.shows("No panel is open"));

    window.click_text("View");
    window.click_text("Search");
    window.click_text("View");
    window.click_text("Notes");

    let bottom_first = ["notes.main", "search.results"];
    assert_eq!(window.tabs(), bottom_first);
    window.click(EDITOR);
    assert_eq!(window.focused(), ["notes.main"]);
}

#[test]
fn open_tab____every_order____puts_panels_where_they_belong() {
    let manifest = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
        "contributes": { "panels": [
            { "id": "center", "title": "C" }, { "id": "left", "title": "L", "dock": "left" },
            { "id": "right", "title": "R", "dock": "right" },
            { "id": "bottom", "title": "B", "dock": "bottom" }
        ] } }"#;
    for (first, second) in [
        ("left", "center"),
        ("right", "center"),
        ("bottom", "center"),
    ] {
        for [a, b] in [[first, second], [second, first]] {
            let modules = ModulesDir::new().with_broken_library("m", manifest);
            let mut window = Window::new(modules);

            window.shell.open_tab(a.to_owned());
            window.shell.open_tab(b.to_owned());
            window.frame(vec![]);

            let mut rects = HashMap::new();
            for (path, id) in window.shell.dock.iter_all_tabs() {
                let leaf = window.shell.dock.leaf(path.node_path()).unwrap();
                rects.insert(id.as_str(), leaf.rect());
            }
            let (center, other) = (rects["center"], rects[first]);
            let in_place = match first {
                "left" => other.max.x <= center.min.x + 1.0,
                "right" => other.min.x >= center.max.x - 1.0,
                _ => other.min.y >= center.max.y - 1.0,
            };
            assert!(in_place, "{a} then {b}: {rects:?}");
            assert!(center.area() > other.area(), "{a} then {b}: {rects:?}");
        }
    }
}

#[test]
fn draw____two_egui_versions____both_paint_and_go_idle() {
    let mut window = Window::with_both_modules();
    // One second, for egui's animations to finish.
    for _ in 0..60 {
        window.frame(vec![]);
    }

    let output = window.frame(vec![]);

    let split = split_height();
    let (upper, lower): (Vec<_>, Vec<_>) = meshes(&output)
        .iter()
        .map(|mesh| mesh.visual_bounding_rect())
        .partition(|rect| rect.center().y < split);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert!(!upper.is_empty() && !lower.is_empty());
    assert_eq!(repaint_delay, Duration::MAX);
}

#[test]
fn draw____pointer_rests_anywhere____goes_idle() {
    let mut window = Window::with_both_modules();
    let mut busy = Vec::new();

    for x in (5..800_u16).step_by(131) {
        for y in (5..600_u16).step_by(29) {
            let pos = pos2(x.into(), y.into());
            window.frame(vec![Event::PointerMoved(pos)]);
            // Long enough for animations, tooltips and the blinking of a text cursor.
            window.time += 10.0;
            for _ in 0..12 {
                window.frame(vec![]);
            }
            let output = window.frame(vec![]);
            let delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
            if delay != Duration::MAX {
                busy.push((pos, delay));
            }
        }
    }

    assert!(busy.is_empty(), "{busy:?}");
}

#[test]
fn typing____two_panels____only_reaches_the_clicked_one() {
    let mut window = Window::with_both_modules();

    window.click(EDITOR);
    assert_eq!(window.focused(), ["notes.main"]);
    window.type_text("note");
    window.click(SEARCH);
    assert_eq!(window.focused(), ["search.results"]);
    window.type_text("kaffe");

    assert_eq!(window.text().as_deref(), Some("kaffe"));
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("note"));
}

#[test]
fn f6____pressed_repeatedly____visits_panels_and_the_shell() {
    let mut window = Window::with_both_modules();
    window.frame(vec![]);
    let mut visited = Vec::new();

    for modifiers in [Modifiers::NONE; 4]
        .into_iter()
        .chain([Modifiers::SHIFT; 2])
    {
        window.key(Key::F6, modifiers);
        visited.push(window.focused().join(" "));
    }

    let expected = [
        "notes.main",
        "search.results",
        "",
        "notes.main",
        "",
        "search.results",
    ];
    assert_eq!(visited, expected);
}

#[test]
fn f6____back_to_panel____continues_in_the_same_field() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("one");

    window.key(Key::F6, Modifiers::NONE);
    window.type_text("lost");
    window.key(Key::F6, Modifiers::SHIFT);
    window.type_text(" two");

    assert_eq!(window.text().as_deref(), Some("one two"));
}

#[test]
fn click____on_a_tab____takes_focus_from_panel() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("a");

    window.click_text("Notes");
    window.type_text("lost");

    assert!(window.focused().is_empty());
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("a"));
}

#[test]
fn separator____dragged____resizes_panels() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("a");
    let split = split_height();
    let from = pos2(400.0, split);
    let to = pos2(400.0, 250.0);

    window.frame(vec![Event::PointerMoved(from)]);
    window.frame(vec![Event::PointerMoved(from)]);
    window.frame(vec![button(from, true)]);
    window.frame(vec![Event::PointerMoved(to)]);
    window.frame(vec![button(to, false)]);
    window.frame(vec![]);

    // The lower panel now covers what was the end of the editor.
    window.click(pos2(300.0, 250.0 + SEARCH.y - split));
    assert_eq!(window.focused(), ["search.results"]);
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("a"));
}

#[test]
fn tab____moved_behind_another____keeps_its_state() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("kept");
    let paths: Vec<TabPath> = window.shell.dock.iter_all_tabs().map(|(p, _)| p).collect();
    let [notes, search] = paths[..] else {
        panic!("there should be two tabs");
    };

    // What dropping the search tab on the notes tab does.
    let target: NodePath = notes.node_path();
    window
        .shell
        .dock
        .move_tab(search, (target, TabInsert::Append));
    window.frame(vec![]);
    window.type_text("lost");
    // From the shell to the notes, which are behind the search panel now.
    window.key(Key::F6, Modifiers::NONE);

    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("kept"));
}

/// The first result, in the lower panel.
const RESULT: Pos2 = pos2(40.0, 470.0);

#[test]
fn search____result_clicked____opens_the_note() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    window.new_note();
    window.type_text("pears");

    window.click(SEARCH);
    window.type_text("apple");
    window.click(RESULT);

    // The other note is selected, and the editor has the focus.
    assert_eq!(window.focused(), ["notes.main"]);
    window.type_text(" and more");
    assert_eq!(window.text().as_deref(), Some("apples and more"));
}

/// Whether the first result is drawn as selected.
fn is_result_highlighted(window: &mut Window) -> bool {
    let fill = window.ctx.global_style().visuals.selection.bg_fill;
    let area = Rect::from_min_max(pos2(0.0, RESULT.y - 9.0), pos2(800.0, RESULT.y + 9.0));
    let meshes = meshes(&window.frame(vec![]));
    meshes.iter().any(|shape| match shape {
        Shape::Mesh(mesh) => {
            let mut vertices = mesh.vertices.iter();
            vertices.any(|vertex| vertex.color == fill && area.contains(vertex.pos))
        }
        _ => false,
    })
}

#[test]
fn search____other_note_selected____highlight_follows() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    window.click(SEARCH);
    window.type_text("apples");
    assert!(is_result_highlighted(&mut window));

    window.new_note();
    assert!(!is_result_highlighted(&mut window));
    window.click(RESULT);

    assert!(is_result_highlighted(&mut window));
}

#[test]
fn search____notes_change_afterwards____results_follow() {
    let mut window = Window::with_both_modules();
    window.click(SEARCH);
    window.type_text("pears");

    window.click(EDITOR);
    window.type_text("pears");
    window.click(RESULT);

    // Without the result there would be nothing to click, and the search panel would have the focus.
    assert_eq!(window.focused(), ["notes.main"]);
}

#[test]
fn search____notes_panel_was_closed____result_opens_it() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    window.shell.dock.retain_tabs(|id| id == "search.results");
    window.frame(vec![]);

    // The search panel starts right below the menu bar now.
    let up = split_height() - MENU_BAR;
    window.click(RESULT - vec2(0.0, up));

    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("apples"));
}

#[test]
fn search____notes_not_loaded____loads_them() {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::new(modules);
    window.shell.dock.retain_tabs(|_| false);
    window.shell.open_tab("search.results".to_owned());

    window.frame(vec![]);

    assert!(window.is_loaded("pw.notes"));
}

#[test]
fn start____notes_missing____search_is_a_problem() {
    let mut window = Window::new(ModulesDir::new().with_module("search"));

    assert!(window.shows("Problems (1)"));
    window.click_text("Edit");
    assert!(window.shows("Find") && !window.shows("Search notes"));
}

#[test]
fn search____open_note_dragged_to_the_editor____stays_as_it_is() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");

    window.frame(vec![Event::PointerMoved(RESULT)]);
    window.frame(vec![button(RESULT, true)]);
    window.frame(vec![Event::PointerMoved(RESULT + vec2(20.0, 0.0))]);
    window.frame(vec![Event::PointerMoved(EDITOR)]);
    window.frame(vec![button(EDITOR, false)]);
    for _ in 0..3 {
        window.frame(vec![]);
    }

    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("apples"));
}

/// From the module on egui 0.35 to the one on egui 0.38.
#[test]
fn search____result_dragged_to_the_editor____adds_its_text() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    window.new_note();
    window.type_text("pears");

    window.frame(vec![Event::PointerMoved(RESULT)]);
    window.frame(vec![button(RESULT, true)]);
    window.frame(vec![Event::PointerMoved(RESULT + vec2(20.0, 0.0))]);
    window.frame(vec![Event::PointerMoved(EDITOR)]);
    // The label at the pointer, which the shell draws.
    assert!(window.shows("apples"));
    window.frame(vec![button(EDITOR, false)]);
    for _ in 0..3 {
        window.frame(vec![]);
    }

    assert!(!window.shows("apples"));
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("pears\napples"));
}

#[test]
fn crashy____text_dragged_to_the_editor____is_added() {
    let modules = ModulesDir::new().with_module("notes").with_module("crashy");
    let mut window = Window::new(modules);
    window.shell.open_tab("crashy.main".to_owned());
    window.click(EDITOR);
    window.type_text("apples");
    // The button "Drag me", in the lower panel.
    let handle = pos2(25.0, split_height() + 118.0);

    window.frame(vec![Event::PointerMoved(handle)]);
    window.frame(vec![button(handle, true)]);
    window.frame(vec![Event::PointerMoved(handle + vec2(20.0, 0.0))]);
    window.frame(vec![Event::PointerMoved(EDITOR)]);
    assert!(window.shows("a label"));
    window.frame(vec![button(EDITOR, false)]);
    for _ in 0..3 {
        window.frame(vec![]);
    }

    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("apples\na text"));
}

impl Window {
    /// A frame in which files are held over this place, or dropped there.
    fn frame_with_files(&mut self, pos: Pos2, held: &[&Path], dropped: &[&Path]) -> FullOutput {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            focused: true,
            hovered_files: held.iter().map(|path| hovered_file(path)).collect(),
            dropped_files: dropped.iter().map(|path| dropped_file(path)).collect(),
            ..RawInput::default()
        };
        // As the system does, `input` has no movements of the pointer.
        self.shell
            .follow_files(&self.ctx, &mut input, |_, _| Some(pos));
        let mut output = self.ctx.run_ui(input, |ui| self.shell.draw(ui));
        output.textures_delta.clear();
        output
    }
}

#[test]
fn files____text_file_dropped_on_the_editor____adds_its_text_and_is_saved() {
    let state = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes");
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    window.click(EDITOR);
    window.type_text("apples");
    window.shell.save();
    // The pointer was elsewhere before.
    window.frame(vec![Event::PointerMoved(pos2(1.0, 1.0))]);
    assert_eq!(window.shell.save_at, None);
    let file = state.path().join("pears.txt");
    fs::write(&file, "pears\r\n").unwrap();

    window.frame_with_files(EDITOR, &[&file], &[]);
    window.frame_with_files(EDITOR, &[], &[&file]);
    for _ in 0..3 {
        window.frame(vec![]);
    }

    assert!(window.shell.save_at.is_some());
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("apples\npears\n"));
}

#[test]
fn files____not_a_text____leaves_the_note() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    let dir = TempDir::new().unwrap();

    window.frame_with_files(EDITOR, &[], &[dir.path()]);
    for _ in 0..3 {
        window.frame(vec![]);
    }

    window.click(EDITOR + vec2(0.0, 50.0));
    assert_eq!(window.text().as_deref(), Some("apples"));
}

#[test]
fn follow_files____held_then_gone____moves_the_pointer_and_takes_it_away() {
    let mut window = Window::new(ModulesDir::new());
    let path = Path::new("/a");

    window.frame_with_files(EDITOR, &[path], &[]);
    assert_eq!(window.ctx.pointer_latest_pos(), Some(EDITOR));
    // Dragged out again, without a drop.
    window.frame_with_files(EDITOR, &[], &[]);

    assert_eq!(window.ctx.pointer_latest_pos(), None);
}

/// The first note in the list.
const FIRST_NOTE: Pos2 = pos2(40.0, 95.0);

impl Window {
    /// With the notes, and a module that selects things.
    fn with_selecting_module() -> Self {
        let manifest = r#"{ "manifest_version": 1, "id": "other", "version": "1.0.0", "abi": 2,
            "contributes": {
                "commands": [
                    { "id": "other.select", "title": "S" },
                    { "id": "other.delete-note", "title": "D" }
                ],
                "menus": [
                    { "path": "Tools/Select a text", "command": "other.select" },
                    { "path": "Tools/Delete the first note", "command": "other.delete-note" }
                ]
            } }"#;
        let modules = ModulesDir::new().with_module("notes");
        Self::new(modules.with_module_as("other", "crashy", manifest))
    }

    fn choose(&mut self, menu: &str, item: &str) {
        self.click_text(menu);
        self.click_text(item);
    }

    fn can_delete(&self) -> bool {
        let catalogue = &self.shell.panels.catalogue;
        catalogue.can_run_command("notes.delete")
    }
}

#[test]
fn delete_note____last_one_deleted____is_disabled() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    window.new_note();
    window.type_text("pears");

    window.choose("File", "Delete note");
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("apples"));
    window.choose("File", "Delete note");
    assert!(!window.can_delete());
    window.choose("File", "Delete note");
    window.new_note();
    window.type_text("plums");

    assert!(window.can_delete());
    assert_eq!(window.text().as_deref(), Some("plums"));
}

#[test]
fn delete_note____something_else_selected____is_disabled() {
    let mut window = Window::with_selecting_module();
    window.click(EDITOR);
    window.type_text("apples");
    assert!(window.can_delete());

    window.choose("Tools", "Select a text");
    assert!(!window.can_delete());
    window.choose("File", "Delete note");
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("apples"));
    window.click(FIRST_NOTE);

    assert!(window.can_delete());
}

#[test]
fn delete_note____other_module_selects_and_runs_it____deletes_that_note() {
    let mut window = Window::with_selecting_module();
    window.click(EDITOR);
    window.type_text("apples");
    window.new_note();
    window.type_text("pears");

    window.choose("Tools", "Delete the first note");

    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("pears"));
    // That note is gone now. The other one has to stay.
    window.choose("Tools", "Delete the first note");
    window.click(FIRST_NOTE);
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("pears"));
}

#[test]
fn problems____panel_is_often_slow____names_it_until_it_is_faster() {
    let mut window = Window::with_both_modules();
    for _ in 0..20 {
        // Only frames that a module draws count.
        window.click(EDITOR);
    }
    assert!(!window.shows("Problems"));
    let time = |window: &Window| window.shell.panels.frame_time("notes.main").unwrap();
    // The search panel was hardly drawn, so nothing is known about it.
    assert_eq!(window.shell.panels.frame_time("search.results"), None);

    window.shell.slow_frame = time(&window) / 2;
    window.frame(vec![]);
    assert!(window.shows("Problems (1)"));
    window.click_text("Problems (1)");
    assert!(window.shows("The panel \"Notes\" (notes.main) is often slow"));
    // A little faster than the limit is not enough.
    window.shell.slow_frame = time(&window) * 3 / 2;
    window.frame(vec![]);
    assert!(window.shows("Problems (1)"));
    window.shell.slow_frame = time(&window) * 3;
    window.frame(vec![]);

    assert!(!window.shows("Problems"));
}

#[test]
fn problems____slow_panel_closed____is_not_named() {
    let mut window = Window::with_both_modules();
    for _ in 0..20 {
        window.click(EDITOR);
    }
    for _ in 0..10 {
        window.frame(vec![]);
    }
    let delay = |output: &FullOutput| output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_ne!(delay(&window.frame(vec![])), Duration::ZERO);
    window.shell.slow_frame = Duration::ZERO;
    // The menu bar of this frame was drawn before that is known, so another one has to follow.
    assert_eq!(delay(&window.frame(vec![])), Duration::ZERO);
    assert!(window.shows("Problems (1)"));

    window.shell.dock.retain_tabs(|id| id != "notes.main");
    window.frame(vec![]);

    assert!(!window.shows("Problems"));
}

#[test]
fn problems____slow_panel_fails____is_not_named_as_slow() {
    let modules = ModulesDir::new().with_module("notes").with_module("crashy");
    let mut window = Window::new(modules);
    window.shell.open_tab("crashy.main".to_owned());
    for _ in 0..20 {
        window.click(SEARCH);
    }
    window.shell.slow_frame = Duration::ZERO;
    window.frame(vec![]);
    assert!(window.shell.slow.contains("crashy.main"));

    window.click_text("Tools");
    window.click_text("Crash the test module");

    assert!(window.shows("This panel stopped working"));
    assert!(!window.shell.slow.contains("crashy.main"));
}

#[test]
fn command____module_panics____others_go_on() {
    let modules = ModulesDir::new().with_module("notes").with_module("crashy");
    let mut window = Window::new(modules);
    window.click(EDITOR);
    window.type_text("a");

    window.click_text("Tools");
    window.click_text("Crash the test module");

    assert!(window.shows("This panel stopped working"));
    assert!(window.shows("Problems (1)"));
    window.click(EDITOR);
    window.type_text("b");
    assert_eq!(window.text().as_deref(), Some("ab"));
}

#[test]
fn panel____button_panics____shows_error_and_others_go_on() {
    let modules = ModulesDir::new().with_module("notes").with_module("crashy");
    let mut window = Window::new(modules);
    window.shell.open_tab("crashy.main".to_owned());
    window.frame(vec![]);

    // Its first line is a label, then come the buttons.
    window.click(pos2(30.0, 444.0));

    assert!(window.shows("the Crash button was clicked"));
    window.click(EDITOR);
    window.type_text("a");
    assert_eq!(window.text().as_deref(), Some("a"));
}

#[test]
fn restart____saved____layout_and_notes_are_back() {
    let dir = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.click(EDITOR);
    window.type_text("kept");
    window.click_text("Edit");
    window.click_text("Search notes");
    window.frame(vec![]);

    let mut window = window.restart();
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("kept"));
}

/// Where floating panels are saved, and how large they are.
fn floating(window: &mut Window) -> serde_json::Value {
    window.shell.save();
    let state = window.shell.state.as_ref().unwrap();
    let layout = state.read(LAYOUT_FILE).unwrap().unwrap();
    let layout: serde_json::Value = serde_json::from_slice(&layout).unwrap();
    let windows = layout["windows"].as_array().unwrap().iter();
    windows
        .map(|window| serde_json::json!([window["position"], window["size"]]))
        .collect()
}

/// With the search in a floating panel that fits only into a large window.
fn window_with_floating_panel(state: StateDir) -> Window {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(state));
    window.size = vec2(1600.0, 1100.0);
    window.shell.open_tab("search.results".to_owned());
    window.frame(vec![]);
    let dock = &mut window.shell.dock;
    let tab = dock.find_tab_from(|id| id == "search.results").unwrap();
    let place = Rect::from_min_size(pos2(900.0, 500.0), vec2(600.0, 500.0));
    dock.detach_tab(tab, place);
    window.wait();
    window
}

#[test]
fn restart____window_was_resized____gets_the_size_again() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    let mut window = Window::with_state(ModulesDir::new(), Some(state.clone()));
    window.size = vec2(1600.0, 1100.0);
    window.frame(vec![]);

    drop(window.restart());

    let viewport = window_size(&state).apply(egui::ViewportBuilder::default());
    assert_eq!(viewport.inner_size, Some(vec2(1600.0, 1100.0)));
    assert_eq!(viewport.maximized, Some(false));
}

#[test]
fn window_size____nothing_usable_saved____is_the_default() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    assert_eq!(window_size(&state), WindowSize::default());
    state.write(LAYOUT_FILE, b"junk").unwrap();

    let size = window_size(&state);

    assert_eq!(size, WindowSize::default());
    // The shell reads it again, and keeps it under another name.
    assert!(state.read(LAYOUT_FILE).unwrap().is_some());
}

#[test]
fn draw____window_was_resized____is_saved_after_a_while() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    let mut window = Window::with_state(ModulesDir::new(), Some(state.clone()));
    window.frame(vec![]);
    window.time += SAVE_DELAY;
    window.frame(vec![]);
    assert_eq!(window.shell.save_at, None);

    window.size = vec2(1600.0, 1100.0);
    window.frame(vec![]);
    window.time += SAVE_DELAY;
    window.frame(vec![]);

    let viewport = window_size(&state).apply(egui::ViewportBuilder::default());
    assert_eq!(viewport.inner_size, Some(vec2(1600.0, 1100.0)));
}

#[test]
fn restart____window_grows_after_the_first_frames____floating_panels_go_back() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_floating_panel(StateDir::new(dir.path()));
    let before = floating(&mut window);

    let mut window = window.restart();
    // As on X11, where the system makes the window as large as it was only after it is shown.
    window.size = vec2(800.0, 600.0);
    window.wait();
    assert_ne!(floating(&mut window), before);
    window.size = vec2(1600.0, 1100.0);
    window.wait();

    assert_eq!(floating(&mut window), before);
}

#[test]
fn restart____user_makes_the_window_larger____floating_panels_stay_where_they_are() {
    let dir = TempDir::new().unwrap();
    let window = window_with_floating_panel(StateDir::new(dir.path()));
    let mut window = window.restart();
    window.size = vec2(800.0, 600.0);
    window.wait();
    let moved = floating(&mut window);

    window.time += 5.0;
    window.size = vec2(1600.0, 1100.0);
    window.wait();

    assert_eq!(floating(&mut window), moved);
}

#[test]
fn restart____panel_was_closed____stays_closed_and_loads_nothing() {
    let dir = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes");
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.frame(vec![]);
    window.shell.dock.retain_tabs(|_| false);

    let mut window = window.restart();
    window.frame(vec![]);

    assert!(window.tabs().is_empty());
    assert!(!window.is_loaded("pw.notes"));
}

#[test]
fn start____layout_unusable____uses_the_default_and_keeps_the_file() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    state.write(LAYOUT_FILE, b"junk").unwrap();
    let modules = ModulesDir::new().with_module("notes");

    let window = Window::with_state(modules, Some(state));

    assert_eq!(window.tabs(), ["notes.main"]);
    let files = std::fs::read_dir(dir.path()).unwrap();
    let mut names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    assert!(names.any(|name| name.starts_with("layout.json.unusable")));
}

#[test]
fn draw____text_typed____is_saved_after_a_while_and_then_goes_idle() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    let modules = ModulesDir::new().with_module("notes");
    let mut window = Window::with_state(modules, Some(state.clone()));
    window.click(EDITOR);
    window.type_text("kept");
    assert_eq!(state.read(LAYOUT_FILE).unwrap(), None);

    window.time += SAVE_DELAY;
    window.frame(vec![]);

    let saved = state.read("module-pw.notes.state").unwrap().unwrap();
    assert!(String::from_utf8(saved).unwrap().contains("kept"));
    assert!(state.read(LAYOUT_FILE).unwrap().is_some());
    assert_eq!(window.shell.save_at, None);
}

#[test]
fn new____each_text_style____has_glyphs_for_european_text() {
    let window = Window::new(ModulesDir::new());

    // Panics if a glyph is missing.
    let output = window.ctx.run_ui(RawInput::default(), |ui| {
        for style in [TextStyle::Body, TextStyle::Monospace, TextStyle::Heading] {
            ui.label(egui::RichText::new("Aa 09 héllo ß Ω Ж … – € → └─").text_style(style));
        }
    });

    assert!(!output.shapes.is_empty());
    output.drop_without_applying_deltas();
}

/// A copy of the panel `notes.note`.
const FIRST: &str = "notes.note#1";

/// With the note `first` open in a tab of its own, which is modified to `first!`.
fn window_with_modified_note(state: Option<StateDir>) -> Window {
    let mut window = Window::with_state(ModulesDir::new().with_module("notes"), state);
    window.click(EDITOR);
    window.type_text("first");
    window.click_text("File");
    window.click_text("Open note in a tab");
    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    window.click(EDITOR);
    window.key(Key::End, Modifiers::COMMAND);
    window.type_text("!");
    assert!(window.shows("first! *"));
    window
}

/// The text of the only note, in the panel that shows all notes.
fn note(window: &mut Window) -> Option<String> {
    window.click_text("Notes");
    window.click(EDITOR);
    window.text()
}

#[test]
fn copies____note_opened_twice____has_one_tab_and_no_place_in_the_view_menu() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");
    window.click_text("Notes");

    window.command("notes.open");

    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert_eq!(window.focused(), [FIRST]);
    assert!(window.shows("first"));
    window.click_text("View");
    assert!(!window.shows("Note\n") && !window.texts().iter().any(|(text, _)| text == "Note"));
}

#[test]
fn close_tab____not_modified____closes_at_once_and_is_forgotten() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");

    window.close_tab("first");

    assert_eq!(window.tabs(), ["notes.main"]);
    assert!(!window.shell.panels.created.contains_key(FIRST));
    // The number is free again, and the module draws the new copy from the start.
    window.command("notes.open");
    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert!(window.shows("first"));
}

#[test]
fn close_tab____modified____can_be_saved() {
    let mut window = window_with_modified_note(None);

    window.close_tab("first! *");
    assert!(window.shows("Save the changes?") && window.shows("• first!"));
    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    window.click_text("Save");

    assert_eq!(window.tabs(), ["notes.main"]);
    assert!(!window.shows("Save the changes?"));
    assert_eq!(note(&mut window).as_deref(), Some("first!"));
}

#[test]
fn close_tab____modified____can_be_discarded() {
    let mut window = window_with_modified_note(None);

    window.close_tab("first! *");
    window.click_text("Discard");

    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(note(&mut window).as_deref(), Some("first"));
}

#[test]
fn close_tab____discarded____frees_textures_only_before_the_next_frame() {
    let mut window = window_with_modified_note(None);
    window.close_tab("first! *");
    let discard = window.place("Discard");

    for event in click(discard) {
        window.frame(vec![event]);
    }

    // The last frame shows the panel, and is not painted yet.
    assert!(window.shell.panels.created.contains_key(FIRST));
    window.frame(vec![]);
    assert!(!window.shell.panels.created.contains_key(FIRST));
}

#[test]
fn close_tab____cancelled____goes_on_in_the_same_field() {
    let mut window = window_with_modified_note(None);

    window.close_tab("first! *");
    window.click_text("Cancel");
    window.type_text("!");

    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert!(!window.shows("Save the changes?"));
    assert_eq!(window.focused(), [FIRST]);
    assert_eq!(window.text().as_deref(), Some("first!!"));
}

#[test]
fn close_tab____answered_with_keys____panel_does_not_get_them() {
    let mut window = window_with_modified_note(None);

    window.close_tab("first! *");
    window.type_text("lost");
    window.key(Key::F6, Modifiers::NONE);
    window.type_text("lost");
    window.key(Key::Escape, Modifiers::NONE);
    window.frame(vec![]);
    assert!(!window.shows("Save the changes?"));
    assert_eq!(window.text().as_deref(), Some("first!"));
    window.close_tab("first! *");
    window.key(Key::Enter, Modifiers::NONE);
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(note(&mut window).as_deref(), Some("first!"));
}

#[test]
fn close_tab____exists_only_once____does_not_ask() {
    let manifest = COPIES.replace("m.copies#1", "m.main");
    let mut window = Window::new(ModulesDir::new().with_module_as("m", "crashy", &manifest));
    window.command("m.open-copy");
    window.command("m.modify");

    window.close_tab("Main");

    assert_eq!(window.tabs(), ["m.copies#1"]);
    assert!(!window.shows("Save the changes?"));
}

#[test]
fn close____nothing_modified____closes() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");

    assert!(!window.close());
    assert!(!window.shows("Save the changes?"));
}

#[test]
fn close____nothing_is_drawn____still_asks() {
    let mut window = window_with_modified_note(None);
    let mut input = RawInput::default();
    let viewport = input.viewports.entry(ViewportId::ROOT).or_default();
    viewport.events = vec![ViewportEvent::Close];

    // What eframe does while the window is minimized.
    let output = window
        .ctx
        .clone()
        .run_logic(&input, |ctx| window.shell.before_frame(ctx));

    let commands = &output.viewport_commands[&ViewportId::ROOT];
    assert!(commands.contains(&ViewportCommand::CancelClose));
    // egui needs a frame to find out how large the question is.
    window.frame(vec![]);
    assert!(window.shows("Save the changes?"));
}

#[test]
fn close____cancelled____asks_again_the_next_time() {
    let mut window = window_with_modified_note(None);

    assert!(window.close());
    window.click_text("Cancel");
    assert!(!window.shows("Save the changes?"));
    assert_eq!(window.focused(), [FIRST]);

    assert!(window.close());
    // Closing it once more changes nothing.
    assert!(window.close());
    assert!(window.shows("Save the changes?"));
}

/// A module with a panel that can be open several times, on this egui version.
fn copies(egui_035: bool) -> ModulesDir {
    let library = if egui_035 {
        ModuleLibrary::build_crashy_on_egui_035()
    } else {
        ModuleLibrary::build("crashy")
    };
    ModulesDir::new().with_bundle("m", COPIES, library.path())
}

const COPIES: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "contributes": {
        "commands": [
            { "id": "m.open-copy", "title": "O" }, { "id": "m.modify", "title": "M" },
            { "id": "m.reload", "title": "R" }, { "id": "m.save-refuse", "title": "S" },
            { "id": "m.save-panic", "title": "S" }, { "id": "m.save-later", "title": "S" },
            { "id": "m.panic", "title": "P" }
        ],
        "panels": [
            { "id": "m.main", "title": "Main", "open": true },
            { "id": "m.copies", "title": "Copies", "many": true }
        ]
    } }"#;

/// The gate of phase 10.
#[rstest]
#[case::egui_038(false)]
#[case::egui_035(true)]
fn copies____side_by_side_changed_and_closed____are_back_after_a_restart(#[case] egui_035: bool) {
    let state = TempDir::new().unwrap();
    let state = Some(StateDir::new(state.path()));
    let mut window = Window::with_state(copies(egui_035), state);
    window.command("m.open-copy");
    window.command("m.open-copy");
    let second = "m.copies#2".to_owned();
    let path = window.shell.dock.find_tab(&second).unwrap();
    window.shell.dock.remove_tab(path);
    let main = window.shell.dock.main_surface_mut();
    main.split_right(NodeIndex::root(), 0.5, vec![second]);
    window.command("m.modify");
    assert!(window.shows("Changed *"));

    // Closing the tab, and then the shell.
    window.close_tab("Changed *");
    assert!(window.shows("They are lost if the tab closes"));
    window.click_text("Cancel");
    assert!(window.close());
    assert!(window.shows("They are lost if the program closes"));
    window.click_text("Save");
    assert!(window.commands.contains(&ViewportCommand::Close));
    assert!(!window.close());
    let mut window = window.restart();

    assert_eq!(window.tabs(), ["m.main", "m.copies#1", "m.copies#2"]);
    assert!(window.shows("Saved"));
    assert!(window.shell.panels.catalogue.modified_panels().is_empty());
}

#[test]
fn close____several_modified____saves_or_names_all() {
    let mut window = Window::new(copies(false));
    for _ in 0..12 {
        window.command("m.open-copy");
        window.command("m.modify");
    }

    assert!(window.close());
    assert!(window.shows("and 2 more"));
    window.click_text("Save all");

    assert!(window.shell.may_close);
    assert!(window.shell.panels.catalogue.modified_panels().is_empty());
}

#[test]
fn save____refused____shows_why_and_can_be_tried_again() {
    let mut window = Window::new(copies(false));
    for command in ["m.open-copy", "m.modify", "m.save-refuse"] {
        window.command(command);
    }

    window.close();
    window.click_text("Save");
    assert!(window.shows("refused on purpose"));
    assert!(!window.shell.may_close);
    window.click_text("Save");

    assert!(window.shell.may_close);
}

#[test]
fn save____takes_longer____closes_when_it_is_done() {
    let mut window = Window::new(copies(false));
    for command in ["m.open-copy", "m.modify", "m.save-later"] {
        window.command(command);
    }

    window.close_tab("Changed *");
    window.click_text("Save");
    assert!(window.shows("They are not saved yet."));
    assert_eq!(window.tabs(), ["m.main", "m.copies#1"]);
    window.command("m.reload");

    assert_eq!(window.tabs(), ["m.main"]);
    assert!(!window.shows("Save the changes?"));
}

#[test]
fn save____module_panics____shell_stays_open_and_says_so() {
    let mut window = Window::new(copies(false));
    for command in ["m.open-copy", "m.modify", "m.save-panic"] {
        window.command(command);
    }
    window.may_fail = true;

    window.close();
    window.click_text("Save");

    assert!(!window.shell.may_close);
    assert!(!window.shows("Save the changes?"));
    assert!(window.shows("Problems (1)") && window.shows("This panel stopped working"));
    // Nothing is left to save.
    assert!(!window.close());
}

#[test]
fn close____module_fails_while_it_is_asked____shell_stays_open() {
    let mut window = Window::new(copies(false));
    window.command("m.open-copy");
    window.command("m.modify");
    window.may_fail = true;
    window.close();

    window
        .shell
        .panels
        .catalogue
        .run_command("m.panic")
        .unwrap_err();
    window.frame(vec![]);

    assert!(!window.shell.may_close);
    assert!(!window.shows("Save the changes?"));
    assert!(window.shows("This panel stopped working"));
}

#[test]
fn close_window____floating_with_a_modified_tab____asks_and_closes_all_its_tabs() {
    let mut window = Window::new(copies(false));
    window.command("m.open-copy");
    window.command("m.open-copy");
    window.command("m.modify");
    let tabs: Vec<String> = ["m.copies#1", "m.copies#2"].map(str::to_owned).into();
    window.shell.dock.retain_tabs(|id| id == "m.main");
    window.shell.dock.add_window(tabs.clone());
    window.frame(vec![]);

    window.shell.panels.to_close = tabs;
    window.frame(vec![]);
    assert!(window.shows("• Changed") && !window.shows("• Copies"));
    window.click_text("Discard");

    assert_eq!(window.tabs(), ["m.main"]);
}

#[test]
fn restart____module_not_drawn_yet____tab_has_its_title_and_can_be_closed() {
    let state = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes");
    let modules = modules.with_module_as("m", "crashy", COPIES);
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    window.click_text("Notes");
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");
    window.close_tab("Notes");
    window.click_text("Main");
    assert_eq!(window.tabs(), ["m.main", FIRST]);

    let mut window = window.restart();
    assert!(window.shows("first"));
    assert!(!window.is_loaded("pw.notes"));
    window.close_tab("first");
    assert_eq!(window.tabs(), ["m.main"]);

    // The module has forgotten it too, or it would try to show the tab that is gone.
    let mut window = window.restart();
    assert!(!window.shows("first"));
    window.click_text("View");
    window.click_text("Notes");
    window.command("notes.open");
    assert_eq!(window.tabs(), ["m.main", "notes.main", FIRST]);
}

#[test]
fn copies____layout_was_lost____note_opens_in_a_new_tab() {
    let state = TempDir::new().unwrap();
    let notes = r#"{ "version": 1, "selected": 1, "notes": [{ "id": 1, "text": "first" }],
        "tabs": { "notes.note#1": 1 } }"#;
    fs::write(state.path().join("module-pw.notes.state"), notes).unwrap();
    let modules = ModulesDir::new().with_module("notes");
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    window.frame(vec![]);

    window.command("notes.open");

    assert_eq!(window.tabs(), ["notes.main", FIRST]);
    assert!(window.shows("first"));
}

#[test]
fn before_frame____nothing_is_drawn____requests_are_answered() {
    let caller = r#"{ "manifest_version": 1, "id": "caller", "version": "1.0.0", "abi": 2,
        "requires": [{ "service": "peer.relay", "version": "^1" }],
        "contributes": { "commands": [{ "id": "caller.request-refuse", "title": "R" }] } }"#;
    let peer = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 2,
        "provides": [{ "service": "peer.relay", "version": "1.0.0" }] }"#;
    let modules = ModulesDir::new()
        .with_module_as("caller", "crashy", caller)
        .with_module_as("peer", "crashy", peer);
    let state = TempDir::new().unwrap();
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("caller.request-refuse").unwrap();

    // What eframe does while the window is minimized.
    let ctx = window.ctx.clone();
    let _ = ctx.run_logic(&RawInput::default(), |ctx| window.shell.before_frame(ctx));

    window.shell.panels.catalogue.save();
    let answer = fs::read_to_string(state.path().join("module-caller.state")).unwrap();
    assert_eq!(answer, "no answer: refused on purpose");
}

/// The shell with `notes` and `crashy`, whose panel is open and may fail.
fn window_with_crashy() -> Window {
    let modules = ModulesDir::new().with_module("notes").with_module("crashy");
    let mut window = Window::new(modules);
    window.shell.open_tab("crashy.main".to_owned());
    window.frame(vec![]);
    window
}

/// Whether the question of `crashy` is shown.
fn is_asked(window: &mut Window) -> bool {
    window.shows("What should the module do?")
}

#[test]
fn dialog____question_open____other_panels_go_on() {
    let mut window = window_with_crashy();

    window.command("crashy.ask");
    // It fades in.
    for _ in 0..30 {
        window.frame(vec![]);
    }
    let output = window.frame(vec![]);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert!(is_asked(&mut window) && window.shows("From the module pw.crashy"));
    window.click(EDITOR);
    window.type_text("meanwhile");

    assert_eq!(repaint_delay, Duration::MAX);
    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("meanwhile"));
    assert!(is_asked(&mut window));

    window.click_text("Go on");

    assert!(!is_asked(&mut window));
    // The user goes on in the panel that they were busy with.
    assert_eq!(window.focused(), ["notes.main"]);
    window.type_text("!");
    assert_eq!(window.text().as_deref(), Some("meanwhile!"));
}

#[rstest]
#[case::button(Key::Enter)]
#[case::escape(Key::Escape)]
fn dialog____answered_with_a_key____returns_to_the_panel(#[case] pressed: Key) {
    let mut window = window_with_crashy();
    window.command("crashy.ask");
    assert_eq!(window.focused(), Vec::<&str>::new());

    window.key(pressed, Modifiers::NONE);
    window.frame(vec![]);

    assert!(!is_asked(&mut window));
    assert_eq!(window.focused(), ["crashy.main"]);
}

#[test]
fn dialog____closed_with_the_mouse____vanishes() {
    let mut window = window_with_crashy();
    window.command("crashy.ask");

    // The cross is at the other end of the title bar.
    let title = window.place("Crashy asks");
    let text = window.place("What should the module do?");
    let mut x = title.x;
    while is_asked(&mut window) && x < 800.0 {
        x += 8.0;
        window.click(pos2(x, title.y));
    }

    assert!(x > text.x, "{x} should be right of the text");
    assert!(!is_asked(&mut window));
    assert!(window.shell.asked.is_empty());
}

#[test]
fn dialog____user_types_in_another_module____waits_for_f6() {
    let mut window = window_with_crashy();
    window.click(EDITOR);
    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("crashy.ask").unwrap();
    // As if a thread of the module had led to the question.
    let _ = catalogue.take_panels_to_show();

    for _ in 0..4 {
        window.type_text("a");
    }
    window.key(Key::Enter, Modifiers::NONE);
    assert!(is_asked(&mut window));
    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("aaaa\n"));

    while !window.focused().is_empty() {
        window.key(Key::F6, Modifiers::NONE);
        window.frame(vec![]);
    }
    window.key(Key::Space, Modifiers::NONE);
    window.frame(vec![]);

    assert!(!is_asked(&mut window));
}

#[test]
fn dialog____module_panics____its_question_vanishes() {
    let mut window = window_with_crashy();
    window.command("crashy.ask");
    assert!(is_asked(&mut window));

    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("crashy.panic").unwrap_err();
    window.frame(vec![]);

    assert!(!is_asked(&mut window));
    assert!(window.shell.asked.is_empty());
    assert!(window.shows("Problems (1)"));
}

#[test]
fn dialog____answer_makes_the_module_fail____others_go_on() {
    let mut window = window_with_crashy();
    window.command("crashy.ask");

    window.click_text("Crash too");

    assert!(!is_asked(&mut window));
    assert!(window.shows("Problems (1)"));
    window.click(EDITOR);
    window.type_text("still works");
    assert_eq!(window.text().as_deref(), Some("still works"));
}

/// Takes the place of the system's dialogs.
#[derive(Default)]
struct Desktop {
    /// What was asked for, and where to send the choice.
    opened: RefCell<Vec<(DialogContent, Sender<DialogChoice>)>>,
    closed: Rc<Cell<usize>>,
}

impl Desktop {
    /// What eframe does before each frame.
    fn follow(&self, window: &mut Window) {
        window.shell.follow_file_dialogs(|_, content| {
            let (sender, receiver) = mpsc::channel();
            self.opened.borrow_mut().push((content.clone(), sender));
            let closed = Rc::clone(&self.closed);
            let close = move || closed.set(closed.get() + 1);
            FileDialog::new(receiver, Some(Box::new(close)))
        });
        window.frame(vec![]);
    }

    /// The user makes a choice in the dialog that was opened last.
    fn choose(&self, window: &mut Window, choice: DialogChoice) {
        let (_, sender) = self.opened.borrow_mut().pop().unwrap();
        sender.send(choice).unwrap();
        for _ in 0..3 {
            self.follow(window);
        }
    }
}

/// The shell with a note, for which the user is choosing a file.
fn window_saving_a_note(text: &str) -> (Window, Desktop) {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text(text);
    window.command("notes.save-as");
    let desktop = Desktop::default();
    for _ in 0..3 {
        desktop.follow(&mut window);
    }
    (window, desktop)
}

#[test]
fn save_note____file_chosen____has_the_text_of_that_moment() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("é.txt");
    let (mut window, desktop) = window_saving_a_note("A/B: é");

    // It was opened only once.
    assert_eq!(desktop.opened.borrow().len(), 1);
    let DialogContent::SaveFile { file_name, .. } = desktop.opened.borrow()[0].0.clone() else {
        panic!("{:?} should be about saving a file", desktop.opened);
    };
    assert_eq!(file_name, "A_B_ é.txt");
    window.type_text(" and more");
    desktop.choose(&mut window, DialogChoice::File(path.clone()));

    assert_eq!(fs::read_to_string(&path).unwrap(), "A/B: é and more");
    assert!(window.shows(&format!("The note was saved as {}", path.display())));
    assert!(window.shell.file_dialogs.is_empty());
    assert!(!window.shows("not saved"));
}

#[rstest]
#[case::nothing_chosen(DialogChoice::Nothing, None)]
#[case::no_desktop(DialogChoice::NotShown("no desktop".to_owned()), Some("no desktop."))]
#[case::no_such_directory(DialogChoice::File("/none/a.txt".into()), Some("/none/a.txt: "))]
fn save_note____not_saved____says_why_unless_the_user_wanted_that(
    #[case] choice: DialogChoice,
    #[case] reason: Option<&str>,
) {
    let (mut window, desktop) = window_saving_a_note("a");

    desktop.choose(&mut window, choice);

    assert_eq!(
        window.shows("The note was not saved"),
        reason.is_some_and(|reason| window.shows(reason))
    );
    if reason.is_some() {
        window.click_text("OK");
    }
    assert!(!window.shows("The note was not saved"));
}

#[test]
fn save_note____deleted_meanwhile____writes_nothing() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a.txt");
    let (mut window, desktop) = window_saving_a_note("a");

    window.command("notes.delete");
    desktop.choose(&mut window, DialogChoice::File(path.clone()));

    assert!(window.shows("It was deleted while you were choosing a file."));
    assert!(!path.exists());
}

#[test]
fn file_dialog____module_panics____is_closed() {
    let mut window = window_with_crashy();
    let desktop = Desktop::default();
    window.command("crashy.open-file");
    desktop.follow(&mut window);
    assert_eq!(desktop.opened.borrow().len(), 1);
    assert_eq!(desktop.closed.get(), 0);

    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("crashy.panic").unwrap_err();
    window.frame(vec![]);
    desktop.follow(&mut window);

    assert_eq!(desktop.closed.get(), 1);
    assert_eq!(desktop.opened.borrow().len(), 1);
}

#[test]
fn file_dialog____shell_closes____is_closed_first() {
    let (mut window, desktop) = window_saving_a_note("a");

    window.shell.on_exit(None);

    assert_eq!(desktop.closed.get(), 1);
}

#[test]
fn file_dialog____thread_is_lost____module_hears_of_it() {
    let (mut window, desktop) = window_saving_a_note("a");

    drop(desktop.opened.take());
    for _ in 0..3 {
        desktop.follow(&mut window);
    }

    assert!(window.shows("the shell has lost the system's dialog."));
}

/// The shell with `notes` and `crashy`, with commands that only tests need.
fn window_with_tasks() -> Window {
    let commands = [
        "start-task",
        "start-fixed-task",
        "step-task",
        "end-task",
        "status",
        "notify",
        "warn",
        "panic",
    ];
    let commands = commands.map(|c| format!(r#"{{ "id": "crashy.{c}", "title": "C" }}"#));
    let manifest = format!(
        r#"{{ "manifest_version": 1, "id": "crashy", "version": "1.0.0", "abi": 2,
            "requires": [{{ "service": "shell.status", "version": "^1.0" }}],
            "contributes": {{ "commands": [{}] }} }}"#,
        commands.join(",")
    );
    let modules = ModulesDir::new().with_module("notes");
    Window::new(modules.with_module_as("crashy", "crashy", &manifest))
}

/// Draws frames for this time, in seconds of egui.
fn wait(window: &mut Window, seconds: f64) {
    let end = window.time + seconds;
    while window.time < end {
        window.frame(vec![]);
    }
}

#[test]
fn status_bar____task_of_a_module____can_be_cancelled_and_goes_idle() {
    let mut window = window_with_tasks();

    // The editor has no focus yet: its cursor would blink.
    window.command("crashy.start-task");
    window.command("crashy.step-task");
    wait(&mut window, 0.5);
    let output = window.frame(vec![]);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert!(window.shows("A task") && window.shows("1 of 2"));
    window.click(EDITOR);
    window.click_text("Cancel");

    assert_eq!(repaint_delay, Duration::MAX);
    assert!(window.shows("Cancelling…"));
    // The user goes on where they were.
    assert_eq!(window.focused(), ["notes.main"]);
    window.type_text("meanwhile");
    assert_eq!(window.text().as_deref(), Some("meanwhile"));

    window.command("crashy.end-task");

    assert!(!window.shows("A task") && !window.shows("Cancelling…"));
}

#[test]
fn status_bar____task_that_can_not_be_cancelled____has_no_button() {
    let mut window = window_with_tasks();

    window.command("crashy.start-fixed-task");

    assert!(window.shows("A fixed task"));
    assert!(!window.shows("Cancel"));
}

#[test]
fn status_bar____several_tasks____menu_lists_and_cancels_each() {
    let mut window = window_with_tasks();
    window.command("crashy.start-fixed-task");
    window.command("crashy.start-task");
    assert!(!window.shows("A task"));

    window.click_text("2 tasks");
    assert!(window.shows("A task"));
    window.click_text("Cancel");

    let tasks = window.shell.panels.catalogue.tasks();
    let cancelled: Vec<bool> = tasks.iter().map(|task| task.cancelled).collect();
    assert_eq!(cancelled, [false, true]);
}

#[test]
fn status_bar____module_panics____is_empty_again() {
    let mut window = window_with_tasks();
    window.command("crashy.status");
    window.command("crashy.start-task");
    assert!(window.shows("crashy is well") && window.shows("A task"));

    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("crashy.panic").unwrap_err();
    window.frame(vec![]);

    assert!(!window.shows("crashy is well") && !window.shows("A task"));
}

#[test]
fn status_bar____very_long_texts____stay_in_the_window() {
    let (mut window, desktop) = window_saving_a_note("a");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(format!("{}.txt", "long ".repeat(40)));

    desktop.choose(&mut window, DialogChoice::File(path));

    let texts = window.texts();
    let text = texts
        .iter()
        .find(|(text, _)| text.starts_with("The note was saved as"));
    let (_, rect) = text.unwrap();
    assert!(rect.right() <= 800.0, "{rect}");
    assert!(rect.top() >= 600.0 - status_bar::HEIGHT, "{rect}");
}

#[test]
fn notification____good_to_know____goes_away_unless_someone_reads_it() {
    let mut window = window_with_tasks();
    window.command("crashy.notify");
    // It fades in.
    wait(&mut window, 0.5);
    let output = window.frame(vec![]);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert!(window.shows("Nothing is wrong."));
    assert!(window.shows("From the module crashy"));
    assert!(repaint_delay > Duration::from_secs(6), "{repaint_delay:?}");

    let place = window.place("From the module crashy");
    window.frame(vec![Event::PointerMoved(place)]);
    wait(&mut window, 20.0);
    assert!(window.shows("Nothing is wrong."));
    window.frame(vec![Event::PointerMoved(EDITOR)]);
    wait(&mut window, 7.0);
    assert!(window.shows("Nothing is wrong."));
    wait(&mut window, 2.0);

    assert!(!window.shows("Nothing is wrong."));
    let output = window.frame(vec![]);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_eq!(repaint_delay, Duration::MAX);
}

#[test]
fn notification____warning____stays_until_it_is_closed() {
    let mut window = window_with_tasks();
    window.click(EDITOR);
    window.command("crashy.warn");
    wait(&mut window, 30.0);
    assert!(window.shows("This is a warning."));

    window.click_text("×");

    assert!(!window.shows("This is a warning."));
    assert_eq!(window.focused(), ["notes.main"]);
    assert!(window.shell.panels.catalogue.notices().is_empty());
}

#[test]
fn notification____module_panics____stays() {
    let mut window = window_with_tasks();
    window.command("crashy.warn");

    let catalogue = &window.shell.panels.catalogue;
    catalogue.run_command("crashy.panic").unwrap_err();
    window.frame(vec![]);

    assert!(window.shows("This is a warning."));
}

/// The shell with `notes`, `search` and an instance of `crashy` that has these commands, as JSON.
fn window_with_commands(commands: &str) -> Window {
    let manifest = format!(
        r#"{{ "manifest_version": 1, "id": "crashy", "version": "1.0.0", "abi": 2,
            "requires": [{{ "service": "shell.status", "version": "^1.0" }}],
            "contributes": {{ "commands": [{commands}] }} }}"#
    );
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::new(modules.with_module_as("crashy", "crashy", &manifest));
    window.shell.open_tab("search.results".to_owned());
    window
}

#[test]
fn shortcut____of_a_command____runs_it_and_typing_goes_on_there() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("first");

    window.key(Key::N, Modifiers::COMMAND);
    window.type_text("second");

    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("second"));

    window.key(Key::F, Modifiers::COMMAND | Modifiers::SHIFT);
    window.type_text("first");

    assert_eq!(window.focused(), ["search.results"]);
    assert_eq!(window.text().as_deref(), Some("first"));
}

#[test]
fn shortcut____in_the_menu____is_shown_and_works_while_it_is_open() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    let save_as = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);

    window.click_text("File");
    let keys = window.ctx.format_shortcut(&save_as);
    assert!(window.shows(&keys), "{keys}");
    window.key(Key::N, Modifiers::COMMAND);
    window.type_text("new");

    assert!(!window.shows(&keys));
    assert_eq!(window.text().as_deref(), Some("new"));
}

#[test]
fn shortcut____held_down____runs_once() {
    let mut window =
        window_with_commands(r#"{ "id": "crashy.start-task", "title": "T", "shortcut": "Mod+T" }"#);

    for _ in 0..5 {
        window.frame(vec![key(Key::T, true, Modifiers::COMMAND)]);
    }

    assert_eq!(window.shell.panels.catalogue.tasks().len(), 1);
}

#[test]
fn shortcut____nothing_selected____does_nothing() {
    let mut window = window_with_commands(
        r#"{ "id": "crashy.start-task", "title": "T", "shortcut": "Mod+T", "needs": "x.y" }"#,
    );
    window.click(EDITOR);

    window.key(Key::T, Modifiers::COMMAND);

    assert!(!window.is_loaded("crashy"));
    assert!(!window.shows("Problems"));
    assert_eq!(window.focused(), ["notes.main"]);
}

#[test]
fn shortcut____while_the_shell_asks____waits_for_the_answer() {
    let mut window = window_with_modified_note(None);
    window.close_tab("first! *");
    window.frame(vec![]);
    assert!(window.shows("Save the changes?"));

    window.key(Key::N, Modifiers::COMMAND);
    window.key(Key::Escape, Modifiers::NONE);
    window.frame(vec![]);

    // The tab of the note still has the focus, and no new one was made.
    assert_eq!(window.text().as_deref(), Some("first!"));
    assert!(!window.shows("Empty note"));
}

#[test]
fn shortcut____two_modules_want_the_same____problems_menu_says_who_has_it() {
    let mut window = window_with_commands(
        r#"{ "id": "crashy.start-task", "title": "Start", "shortcut": "Mod+N" }"#,
    );

    let title = "Problems (1)";
    window.click_text(title);

    assert!(window.shows("has no shortcut, since"));
}

/// One module wants every shortcut there is. Text can be written, changed and undone all the same.
#[rstest]
#[case::egui_038("notes.main", EDITOR)]
#[case::egui_035("search.results", SEARCH)]
fn text_field____module_wants_all_shortcuts____gets_every_key_it_needs(
    #[case] panel_id: &str,
    #[case] field: Pos2,
) {
    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const COMMAND: Modifiers = Modifiers::COMMAND;
    let is_mac = cfg!(target_os = "macos");
    // As the systems send it. The arrows and Backspace act on words with another key on macOS.
    let ctrl = if is_mac {
        Modifiers::CTRL
    } else {
        Modifiers::CTRL | COMMAND
    };
    let word = if is_mac { Modifiers::ALT } else { ctrl };
    // What becomes of "one two" with the cursor at its end.
    let cases: [(&[(Key, Modifiers)], &str); 13] = [
        (&[(Key::Backspace, NONE)], "one tw"),
        (&[(Key::Backspace, word)], "one "),
        (&[(Key::Home, NONE), (Key::Delete, NONE)], "ne two"),
        (&[(Key::Home, SHIFT), (Key::Delete, NONE)], ""),
        (&[(Key::ArrowLeft, SHIFT), (Key::Delete, NONE)], "one tw"),
        (&[(Key::ArrowLeft, word), (Key::Delete, NONE)], "one wo"),
        (&[(Key::A, COMMAND), (Key::Backspace, NONE)], ""),
        (&[(Key::H, ctrl)], "one tw"),
        (&[(Key::W, ctrl)], "one "),
        (&[(Key::U, ctrl)], ""),
        (&[(Key::Home, NONE), (Key::K, ctrl)], ""),
        (&[(Key::Z, COMMAND)], "one"),
        (&[(Key::Z, COMMAND), (Key::Z, COMMAND | SHIFT)], "one two"),
    ];
    let letters = ('A'..='Z').flat_map(|c| [format!("Mod+{c}"), format!("Mod+Shift+{c}")]);
    let others = (1..=12).flat_map(|n| [format!("F{n}"), format!("Shift+F{n}")]);
    let commands = letters.chain(others).enumerate().map(|(index, keys)| {
        format!(r#"{{ "id": "crashy.{index}", "title": "C", "shortcut": "{keys}" }}"#)
    });
    let mut window = window_with_commands(&commands.collect::<Vec<_>>().join(","));
    window.click(field);

    for (keys, expected) in cases {
        window.key(Key::A, COMMAND);
        for typed in ["one", " two"] {
            window.type_text(typed);
            // Then it is a step of its own for undo.
            wait(&mut window, 2.0);
        }
        for (pressed, modifiers) in keys {
            window.key(*pressed, *modifiers);
        }

        // Nothing is copied if the field is empty.
        assert_eq!(window.text().unwrap_or_default(), expected, "{keys:?}");
    }
    // As the system sends them: the key and the character.
    window.key(Key::A, COMMAND);
    for modifiers in [NONE, SHIFT] {
        for c in 'A'..='Z' {
            let pressed = Key::from_name(&c.to_string()).unwrap();
            window.frame(vec![
                key(pressed, true, modifiers),
                Event::Text(c.to_string()),
            ]);
            window.frame(vec![key(pressed, false, modifiers)]);
        }
    }

    let alphabet: String = ('A'..='Z').collect();
    assert_eq!(window.text(), Some(alphabet.repeat(2)));
    assert_eq!(window.focused(), [panel_id]);
    assert!(!window.is_loaded("crashy"));
}

/// Two notes in tabs of their own, side by side, each with a change that is not saved. The second one has the focus.
fn window_with_two_modified_notes() -> Window {
    let mut window = window_with_modified_note(None);
    window.key(Key::N, Modifiers::COMMAND);
    window.type_text("second");
    window.command("notes.open");
    window.click(EDITOR);
    window.key(Key::End, Modifiers::COMMAND);
    window.type_text("!");
    window
}

/// The standard commands whose menu items are not disabled now, if the panel can still be seen.
fn offered(window: &mut Window) -> Vec<Standard> {
    window.frame(vec![]);
    window.shell.offered(window.shell.last_focused.as_deref())
}

#[test]
fn save____by_key____saves_only_the_panel_with_the_focus() {
    let mut window = window_with_two_modified_notes();
    let modified = |window: &Window| window.shell.panels.catalogue.modified_panels();
    assert_eq!(modified(&window), [FIRST, "notes.note#2"]);

    window.key(Key::S, Modifiers::COMMAND);

    assert_eq!(modified(&window), [FIRST]);
    assert_eq!(window.focused(), ["notes.note#2"]);
    // Nothing has the focus now.
    window.click_text("Notes");
    assert!(window.focused().is_empty());
    window.key(Key::S, Modifiers::COMMAND);
    assert_eq!(modified(&window), [FIRST]);
}

#[test]
fn save____by_menu____is_for_the_panel_that_had_the_focus() {
    let mut window = window_with_modified_note(None);

    window.click_text("File");
    window.click_text("Save");
    window.type_text("?");

    // The menu was closed, and what was typed went on where it was before.
    assert_eq!(window.focused(), [FIRST]);
    assert_eq!(window.text().as_deref(), Some("first!?"));
    assert_eq!(note(&mut window).as_deref(), Some("first!"));
}

#[test]
fn save____module_refuses____user_is_told() {
    let mut window = Window::new(ModulesDir::new().with_module_as("m", "crashy", COPIES));
    window.command("m.open-copy");
    window.command("m.modify");
    window.command("m.save-refuse");
    window.frame(vec![]);

    window.key(Key::S, Modifiers::COMMAND);

    assert!(window.shows("refused on purpose"));
    assert_eq!(window.shell.panels.catalogue.modified_panels().len(), 1);
    assert!(!window.shows("Problems"));

    window.key(Key::S, Modifiers::COMMAND);

    assert!(window.shell.panels.catalogue.modified_panels().is_empty());
}

#[test]
fn undo____by_key_and_by_menu____changes_the_note_and_typing_goes_on() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    for typed in ["one", " two", " three"] {
        window.type_text(typed);
        // Then it is a step of its own.
        wait(&mut window, 2.0);
    }

    window.key(Key::Z, Modifiers::COMMAND);
    window.click_text("Edit");
    window.click_text("Undo");
    window.type_text("!");

    assert_eq!(window.text().as_deref(), Some("one!"));
}

#[test]
fn undo____held_down____goes_on_until_redo_brings_some_back() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    for typed in ["a", "b", "c", "d"] {
        window.type_text(typed);
        wait(&mut window, 2.0);
    }

    for _ in 0..3 {
        window.frame(vec![key(Key::Z, true, Modifiers::COMMAND)]);
    }
    window.frame(vec![key(Key::Z, false, Modifiers::COMMAND)]);
    // Reading the text would move the cursor, and egui forgets then what was undone. So this counts on: only from "a",
    // two steps lead to "abc".
    window.key(Key::Y, Modifiers::COMMAND);
    window.click_text("Edit");
    window.click_text("Redo");

    assert_eq!(window.text().as_deref(), Some("abc"));
}

#[test]
fn find____in_the_search_panel____leads_to_its_field() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    // In the panel, but not in its field.
    window.click(pos2(400.0, 560.0));
    assert_eq!(window.focused(), ["search.results"]);

    window.key(Key::F, Modifiers::COMMAND);
    window.type_text("app");

    assert_eq!(window.text().as_deref(), Some("app"));
}

#[test]
fn offered____standard_commands____follow_the_panel_that_is_used() {
    let mut window = Window::with_both_modules();

    assert_eq!(offered(&mut window), []);
    window.click(EDITOR);
    assert_eq!(offered(&mut window), [Standard::Undo, Standard::Redo]);
    // A menu does not change that.
    window.click_text("Edit");
    assert_eq!(offered(&mut window), [Standard::Undo, Standard::Redo]);
    // The first click only closes the menu.
    window.click(SEARCH);
    window.click(SEARCH);
    assert_eq!(offered(&mut window), [Standard::Find]);
}

#[test]
fn is_visible____another_tab_in_front____menus_are_not_for_the_hidden_one() {
    let mut window = window_with_modified_note(None);
    assert!(window.shell.is_visible(FIRST));

    window.click_text("Notes");

    assert_eq!(window.shell.last_focused.as_deref(), Some(FIRST));
    assert!(!window.shell.is_visible(FIRST));
    window.click_text("File");
    window.click_text("Save");
    assert_eq!(window.shell.panels.catalogue.modified_panels(), [FIRST]);
}

/// Presses keys one after the other, without modifiers. The frames after each give egui time to move the focus.
fn press(window: &mut Window, keys: &[Key]) {
    for key in keys {
        window.key(*key, Modifiers::NONE);
        window.frame(vec![]);
        window.frame(vec![]);
    }
}

/// The module `m`, with a panel and two menus. One has a submenu, and their items open copies or do nothing.
const MENUS: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "contributes": {
        "commands": [
            { "id": "m.open-copy", "title": "Open a copy" }, { "id": "m.modify", "title": "Modify" },
            { "id": "m.reload", "title": "Reload" }
        ],
        "menus": [
            { "path": "Tools/More/Change", "command": "m.modify" },
            { "path": "Tools/More/Copy", "command": "m.open-copy" },
            { "path": "Tools/Last", "command": "m.reload" }
        ],
        "panels": [
            { "id": "m.main", "title": "Main", "open": true },
            { "id": "m.copies", "title": "Copies", "many": true }
        ]
    } }"#;

fn window_with_menus() -> Window {
    Window::new(ModulesDir::new().with_module_as("m", "crashy", MENUS))
}

const FIND_COMMAND: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

#[test]
fn menus____by_keyboard____run_a_command_and_typing_goes_on() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("one");
    wait(&mut window, 2.0);
    window.type_text(" two");
    wait(&mut window, 2.0);

    press(&mut window, &[Key::F10]);
    assert!(window.shows("Delete note"));
    assert!(window.focused().is_empty());
    // Undo is the first item in the menu Edit.
    press(&mut window, &[Key::ArrowRight, Key::ArrowDown, Key::Enter]);
    window.type_text("!");

    assert!(!window.shows("Undo"));
    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("one!"));
}

#[rstest]
#[case::escape(Key::Escape)]
#[case::same_key(Key::F10)]
fn menus____closed_by_keyboard____panel_has_the_focus_again(#[case] close: Key) {
    let mut window = window_with_modified_note(None);

    press(&mut window, &[Key::F10, Key::ArrowDown, close]);
    window.type_text("?");

    assert!(!window.shell.menus.is_open());
    assert!(!window.shows("Delete note"));
    assert_eq!(window.focused(), [FIRST]);
    assert_eq!(window.text().as_deref(), Some("first!?"));
}

#[test]
fn menus____left_and_right____go_round_the_bar() {
    let mut window = window_with_menus();
    // Only one of these is in each menu.
    let items = ["Save", "Undo", "Main", "Last", "Find command…"];
    let open = |window: &mut Window| {
        let texts = window.texts();
        // The tab of the panel is called Main as well.
        let below = |rect: &Rect| rect.top() > MENU_BAR && rect.left() < 400.0;
        let shown = |item: &&&str| {
            let mut texts = texts
                .iter()
                .filter(|(text, rect)| text == **item && below(rect));
            let tab = usize::from(**item == "Main");
            texts.nth(tab).is_some()
        };
        items.iter().filter(shown).copied().collect::<Vec<_>>()
    };

    press(&mut window, &[Key::F10]);
    let mut seen = vec![open(&mut window)];
    for _ in 0..items.len() {
        press(&mut window, &[Key::ArrowRight]);
        seen.push(open(&mut window));
    }
    press(&mut window, &[Key::ArrowLeft]);
    seen.push(open(&mut window));

    assert_eq!(seen[..5], items.map(|item| vec![item]));
    assert_eq!(seen[5], ["Save"]);
    assert_eq!(seen[6], ["Find command…"]);
}

#[test]
fn menus____submenu_by_keyboard____opens_and_closes_before_the_bar_moves() {
    let mut window = window_with_menus();
    press(&mut window, &[Key::F10, Key::ArrowLeft, Key::ArrowLeft]);
    assert!(window.shows("More") && !window.shows("Copy"));

    press(&mut window, &[Key::ArrowDown, Key::ArrowRight]);
    assert!(window.shows("More") && window.shows("Copy"));
    press(&mut window, &[Key::ArrowLeft]);
    assert!(window.shows("More"));
    press(&mut window, &[Key::ArrowRight, Key::ArrowDown, Key::Enter]);

    assert!(!window.shell.menus.is_open());
    assert_eq!(window.tabs(), ["m.main", "m.copies#1"]);
    // From an item in a submenu, Right leads on.
    press(&mut window, &[Key::F10, Key::ArrowLeft, Key::ArrowLeft]);
    press(
        &mut window,
        &[Key::ArrowDown, Key::ArrowRight, Key::ArrowRight],
    );
    assert!(window.shows("Find command…") && !window.shows("More"));
}

#[test]
fn menus____mouse_rests_on_the_bar____keyboard_still_leads_on() {
    let mut window = window_with_menus();
    window.click_text("File");
    assert!(window.shows("Save"));

    press(&mut window, &[Key::ArrowRight]);
    assert!(window.shows("Undo") && !window.shows("Save"));
    // One that moves opens the menu below it.
    let file = window.place("File");
    window.frame(vec![Event::PointerMoved(file + vec2(1.0, 0.0))]);
    window.frame(vec![]);

    assert!(window.shows("Save") && !window.shows("Undo"));
}

#[test]
fn menus____next_panel_by_key____are_closed() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);

    press(&mut window, &[Key::F10, Key::ArrowDown, Key::F6]);

    assert!(!window.shell.menus.is_open());
    assert_eq!(window.focused().len(), 1);
}

#[test]
fn menus____click_on_another_panel____keeps_the_focus_there() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    press(&mut window, &[Key::F10, Key::ArrowDown]);

    window.click(SEARCH);
    window.click(SEARCH);
    window.frame(vec![]);

    assert!(!window.shell.menus.is_open());
    assert_eq!(window.focused(), ["search.results"]);
}

#[test]
fn menus____problems____are_reached_by_keyboard() {
    let mut window = Window::new(ModulesDir::new().with_module("search"));

    press(&mut window, &[Key::F10, Key::ArrowLeft]);

    assert!(window.shows("notes.store"));
}

#[test]
fn search_commands____name_typed____runs_the_command() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");

    window.key(Key::P, FIND_COMMAND);
    assert!(window.focused().is_empty());
    window.type_text("search");
    window.frame(vec![]);
    assert!(window.shows("Search notes") && !window.shows("New note"));
    press(&mut window, &[Key::Enter]);
    window.type_text("app");

    assert!(window.shell.search.is_none());
    assert_eq!(window.focused(), ["search.results"]);
    assert_eq!(window.text().as_deref(), Some("app"));
}

#[test]
fn search_commands____cancelled____typing_goes_on_in_the_panel() {
    let mut window = window_with_modified_note(None);

    window.key(Key::P, FIND_COMMAND);
    window.type_text("save");
    press(&mut window, &[Key::Escape]);
    window.type_text("?");

    assert!(window.shell.search.is_none());
    assert_eq!(window.focused(), [FIRST]);
    assert_eq!(window.text().as_deref(), Some("first!?"));
}

#[test]
fn search_commands____standard_command____is_for_the_panel_from_before() {
    let mut window = window_with_modified_note(None);

    window.key(Key::P, FIND_COMMAND);
    window.type_text("save");
    press(&mut window, &[Key::Enter]);

    assert!(window.shell.panels.catalogue.modified_panels().is_empty());
    assert_eq!(window.focused(), [FIRST]);
}

#[test]
fn search_commands____not_possible_now____are_not_offered() {
    let mut window = window_with_commands(
        r#"{ "id": "crashy.notify", "title": "Notify" },
           { "id": "crashy.warn", "title": "Warn", "needs": "x.y" }"#,
    );

    window.key(Key::P, FIND_COMMAND);

    // Nothing of that kind is selected, and no panel is used.
    assert!(window.shows("Notify"));
    assert!(!window.shows("Warn") && !window.shows("Undo"));
}

#[test]
fn search_commands____from_the_menu____enter_does_not_choose_at_once() {
    let mut window = window_with_menus();

    // It is the third item of the last menu.
    press(
        &mut window,
        &[
            Key::F10,
            Key::ArrowLeft,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::ArrowDown,
            Key::Enter,
        ],
    );
    assert!(window.shell.search.is_some());
    assert_eq!(window.tabs(), ["m.main"]);
    // Up from the first entry leads to the last one, which is the panel.
    press(&mut window, &[Key::ArrowUp, Key::ArrowDown, Key::Enter]);

    assert!(window.shell.search.is_none());
    assert_eq!(window.tabs(), ["m.main", "m.copies#1"]);
}

#[test]
fn menus_and_search____closed____shell_goes_idle() {
    let mut window = window_with_menus();
    let repaint_delay = |window: &mut Window| {
        // What fades out has to be gone.
        wait(window, 0.5);
        window.frame(vec![]).viewport_output[&ViewportId::ROOT].repaint_delay
    };

    press(&mut window, &[Key::F10, Key::ArrowDown]);
    let menu_open = repaint_delay(&mut window);
    press(&mut window, &[Key::Escape]);
    let menu_closed = repaint_delay(&mut window);
    window.key(Key::P, FIND_COMMAND);
    press(&mut window, &[Key::Escape]);
    let search_closed = repaint_delay(&mut window);

    assert_eq!([menu_open, menu_closed, search_closed], [Duration::MAX; 3]);
}

#[test]
fn search_commands____clicked____runs_the_command() {
    let mut window = window_with_menus();

    window.key(Key::P, FIND_COMMAND);
    wait(&mut window, 0.5);
    let texts = window.texts();
    let row = texts
        .iter()
        .find(|(text, _)| text.starts_with("Open a copy"));
    let row = row.map(|(_, rect)| rect.center());
    window.click(row.unwrap());

    assert!(window.shell.search.is_none());
    assert_eq!(window.tabs(), ["m.main", "m.copies#1"]);
}

#[test]
fn search_commands____window_closes____question_comes_first() {
    let mut window = window_with_modified_note(None);
    window.key(Key::P, FIND_COMMAND);

    assert!(window.close());
    window.frame(vec![]);
    press(&mut window, &[Key::P]);

    assert!(window.shell.search.is_none());
    assert!(window.shows("Save the changes?"));
}

/// The gate of phase 12, as far as it can be tested without a person.
#[test]
fn keyboard____note_written_saved_and_found____without_the_mouse() {
    let mut window = Window::with_both_modules();

    window.key(Key::N, Modifiers::COMMAND);
    window.type_text("apples");
    window.key(Key::N, Modifiers::COMMAND);
    window.type_text("pears");
    window.key(Key::P, FIND_COMMAND);
    window.type_text("open note");
    press(&mut window, &[Key::Enter]);
    window.frame(vec![]);
    window.key(Key::End, Modifiers::COMMAND);
    window.type_text(" and plums");
    assert_eq!(window.shell.panels.catalogue.modified_panels().len(), 1);
    window.key(Key::S, Modifiers::COMMAND);
    assert!(window.shell.panels.catalogue.modified_panels().is_empty());
    window.key(Key::F, Modifiers::COMMAND | Modifiers::SHIFT);
    window.frame(vec![]);
    window.type_text("apples");
    // From the field to the only result.
    press(&mut window, &[Key::Tab, Key::Enter]);

    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(note(&mut window).as_deref(), Some("apples"));
}

/// A tag in the panel `tags.main`, from its corner: `Line 1/Boiler/Pressure`.
const TAG: Vec2 = vec2(100.0, 92.0);

impl Window {
    /// Where a panel is shown.
    fn panel(&self, panel_id: &str) -> Rect {
        let path = self.shell.dock.find_tab(&panel_id.to_owned()).unwrap();
        self.shell.dock.leaf(path.node_path()).unwrap().viewport
    }

    /// Goes on for a while, and until no module waits for values. Their source works on a thread.
    fn wait(&mut self) {
        let start = Instant::now();
        let mut quiet = 0;
        while quiet < 40 {
            assert!(start.elapsed() < PATIENCE, "a module still waits");
            self.frame(vec![]);
            thread::sleep(Duration::from_millis(3));
            let is_waiting = self.shell.panels.catalogue.has_open_requests();
            quiet = if is_waiting { 0 } else { quiet + 1 };
        }
    }

    /// Goes on until this is the case.
    fn wait_until(&mut self, mut is_done: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while !is_done(self) {
            assert!(start.elapsed() < PATIENCE, "it never happened");
            self.frame(vec![]);
            thread::sleep(Duration::from_millis(3));
        }
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for step in [0.3, 0.6, 1.0, 1.0] {
            self.frame(vec![Event::PointerMoved(from + (to - from) * step)]);
        }
        self.frame(vec![button(to, false)]);
        self.wait();
    }
}

impl Window {
    /// Chooses a page in the window with options. A tab can have the same title, but is drawn before that.
    fn choose_page(&mut self, title: &str) {
        let texts = self.texts();
        let entry = texts.iter().rfind(|(text, _)| text == title);
        self.click(entry.unwrap().1.center());
        self.wait();
    }
}

/// The options that are saved, as they are in the file.
fn saved_appearance(window: &Window) -> String {
    let state = window.shell.state.as_ref().unwrap();
    let saved = state.read(APPEARANCE_FILE).unwrap().unwrap();
    String::from_utf8(saved).unwrap()
}

#[test]
fn options____changed____count_at_once_and_after_a_restart() {
    let state = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    window.shell.open_tab("search.results".to_owned());
    window.click(EDITOR);
    window.key(Key::Comma, Modifiers::COMMAND);
    window.wait();
    let frames = |window: &Window| {
        ["notes.main", "search.results"].map(|panel_id| {
            let panel = window.shell.panels.created[panel_id].as_ref();
            panel.unwrap().frames()
        })
    };
    let before = frames(&window);

    window.click_text("Light");
    window.click_text("Larger");
    window.click_text("Larger");
    window.wait();

    // Both panels have other colors now, on both egui versions.
    let after = frames(&window);
    assert!(after[0] > before[0] && after[1] > before[1]);
    assert_eq!(window.ctx.theme(), egui::Theme::Light);
    assert!(window.shows("120 %"));
    let mut window = window.restart();
    window.frame(vec![]);
    assert_eq!(window.ctx.theme(), egui::Theme::Light);
    assert_eq!(window.ctx.zoom_factor(), 1.2);
    assert!(!window.shows("Larger"), "the window should be closed");
    assert!(saved_appearance(&window).contains("light"));
}

#[rstest]
#[case::light(egui::Visuals::light())]
#[case::dark(egui::Visuals::dark())]
fn clear_color____any_theme____is_the_color_of_panels(#[case] visuals: egui::Visuals) {
    let window = Window::new(ModulesDir::new());

    let color = window.shell.clear_color(&visuals);

    assert_eq!(color, visuals.panel_fill.to_normalized_gamma_f32());
}

/// On other systems, winit says it.
#[cfg(target_os = "linux")]
#[rstest]
#[case::nothing_known(None, None, egui::Theme::Dark)]
#[case::desktop_answers(Some(egui::Theme::Light), None, egui::Theme::Light)]
#[case::winit_knows(Some(egui::Theme::Dark), Some(egui::Theme::Light), egui::Theme::Light)]
fn raw_input_hook____as_the_system____has_the_theme_of_the_desktop(
    #[case] desktop: Option<egui::Theme>,
    #[case] winit: Option<egui::Theme>,
    #[case] expected: egui::Theme,
) {
    let mut window = Window::new(ModulesDir::new());
    let (sender, changes) = mpsc::channel();
    window.shell.system_theme = Some(SystemTheme::new(changes));
    sender.send(desktop).unwrap();

    let mut input = RawInput {
        system_theme: winit,
        ..RawInput::default()
    };
    window.shell.raw_input_hook(&window.ctx, &mut input);
    let output = window.ctx.run_ui(input, |_| {});
    output.drop_without_applying_deltas();

    assert_eq!(window.ctx.theme(), expected);
}

#[test]
fn start____options_unusable____uses_the_default_and_keeps_the_file() {
    let state = TempDir::new().unwrap();
    fs::write(state.path().join(APPEARANCE_FILE), "damaged").unwrap();

    let mut window = Window::with_state(ModulesDir::new(), Some(StateDir::new(state.path())));
    window.frame(vec![]);
    let window = window.restart();

    assert!(saved_appearance(&window).contains("system"));
    let files = fs::read_dir(state.path()).unwrap();
    let mut names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    assert!(names.any(|name| name.starts_with("appearance.json.unusable-")));
}

#[test]
fn options____closed_with_escape____typing_goes_on_in_the_panel() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("a");

    window.key(Key::Comma, Modifiers::COMMAND);
    window.wait();
    assert!(window.shows("Appearance"));
    assert!(window.focused().is_empty());
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();
    window.type_text("b");

    assert!(!window.shows("Appearance"));
    assert_eq!(window.text().as_deref(), Some("ab"));
}

#[test]
fn options____user_works_elsewhere____stay_open_and_get_no_keys() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click_text("Tools");
    window.click_text("Options…");
    window.wait();

    // Beside the window with options.
    window.click(pos2(400.0, 60.0));
    window.type_text("a");
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();

    assert_eq!(window.focused(), ["notes.main"]);
    assert!(window.shows("Appearance"));
    window.frame(vec![]);
    let output = window.frame(vec![]);
    let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_eq!(repaint_delay, Duration::MAX, "the shell should go idle");
}

/// With the notes and the test module, whose settings page looks like its panel.
fn window_with_pages() -> Window {
    let mut window = Window::new(ModulesDir::new().with_module("notes").with_module("crashy"));
    window.may_fail = true;
    window.click(EDITOR);
    window
}

/// The corner of a settings page, in the window with options as it opens first.
const PAGE: Pos2 = pos2(267.0, 161.0);
/// The button of the test module that makes it panic, in its settings page.
const CRASH: Pos2 = pos2(297.0, 213.0);

#[test]
fn options____opened____load_a_module_only_for_its_page() {
    let mut window = window_with_pages();

    window.key(Key::Comma, Modifiers::COMMAND);
    window.wait();
    assert!(window.shows("Test module") && window.shows("Larger"));
    assert!(!window.is_loaded("pw.crashy"));
    window.click_text("Test module");
    window.wait();

    assert!(window.is_loaded("pw.crashy"));
    assert!(!window.shows("Larger"));
    assert!(!window.tabs().contains(&"crashy.settings"));
}

#[test]
fn options____page_panics____window_and_other_pages_go_on() {
    let mut window = window_with_pages();
    window.key(Key::Comma, Modifiers::COMMAND);
    window.wait();
    window.click_text("Test module");
    window.wait();

    window.click(CRASH);
    window.wait();

    assert!(window.shows("This panel stopped working"));
    window.click_text("Appearance");
    window.click_text("Light");
    assert_eq!(window.ctx.theme(), egui::Theme::Light);
    window.click(pos2(400.0, 60.0));
    window.type_text("still works");
    assert_eq!(window.text().as_deref(), Some("still works"));
}

#[test]
fn options____module_wants_its_page____has_the_focus_until_f6() {
    let mut window = window_with_pages();

    window.command("crashy.show-settings");
    window.wait();
    assert_eq!(
        window.shell.focused(&window.ctx).as_deref(),
        Some("crashy.settings")
    );
    // The module gets this key.
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();
    assert!(window.shell.options.is_open());
    // Leads to the shell, to the only tab, to the list of pages, and back to the page.
    let mut stops = Vec::new();
    for _ in 0..4 {
        window.key(Key::F6, Modifiers::NONE);
        window.wait();
        stops.push(match window.shell.focused(&window.ctx) {
            Some(panel_id) => panel_id,
            None if window.shell.options.has_focus() => "list".to_owned(),
            None => "shell".to_owned(),
        });
    }

    assert_eq!(stops, ["shell", "notes.main", "list", "crashy.settings"]);
    window.key(Key::F6, Modifiers::SHIFT);
    window.wait();
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();
    assert!(!window.shell.options.is_open());
    assert_eq!(window.focused(), ["notes.main"]);
}

#[test]
fn search_commands____name_of_a_page____opens_it() {
    let mut window = window_with_pages();

    window.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
    window.type_text("test module options");
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();

    assert_eq!(window.shell.options.page(), Some("crashy.settings"));
    assert_eq!(
        window.shell.focused(&window.ctx).as_deref(),
        Some("crashy.settings")
    );
}

#[test]
fn options____closed_while_the_page_asks____answer_does_not_open_them_again() {
    let mut window = window_with_pages();
    window.command("crashy.show-settings");
    window.wait();
    // The question belongs to the module of the page, so it may take the focus from that.
    window
        .shell
        .panels
        .catalogue
        .run_command("crashy.ask")
        .unwrap();
    // The panel of the command would get the focus otherwise.
    drop(window.shell.panels.catalogue.take_panels_to_show());
    window.wait();
    assert!(is_asked(&mut window));

    window.shell.options.close();
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();

    assert!(!is_asked(&mut window));
    assert!(!window.shell.options.is_open());
}

#[test]
fn reset_layout____panels_moved_and_closed____are_back_and_copies_stay() {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::new(modules);
    window.click(EDITOR);
    window.type_text("a");
    window.command("notes.open");
    window.type_text("b");
    window.command("search.open");
    window.close_tab("Notes");
    // Below the search, where the copy would not go by itself.
    let copy = window
        .shell
        .dock
        .find_tab_from(|id| id == "notes.note#1")
        .unwrap();
    let search = window
        .shell
        .dock
        .find_tab_from(|id| id == "search.results")
        .unwrap();
    let below = TabInsert::Split(Split::Below);
    window
        .shell
        .dock
        .move_tab(copy, (search.node_path(), below));
    window.frame(vec![]);
    window
        .shell
        .panels
        .catalogue
        .run_command("notes.show")
        .unwrap();
    drop(window.shell.panels.catalogue.take_panels_to_show());
    assert!(!window.tabs().contains(&"notes.main"));

    window.click_text("View");
    window.click_text("Reset layout");
    window.wait();

    // As at the first start, and the copy where its manifest wants it.
    assert_eq!(window.tabs(), ["notes.main", "notes.note#1"]);
    let dock = &window.shell.dock;
    let nodes: Vec<_> = dock
        .iter_all_tabs()
        .map(|(path, _)| path.node_path())
        .collect();
    assert_eq!(nodes[0], nodes[1]);
    assert_eq!(
        window.shell.panels.catalogue.modified_panels(),
        ["notes.note#1"]
    );
    window.command("search.open");
    window.type_text("a");
    assert_eq!(window.focused(), ["search.results"]);
}

#[test]
fn reset_layout____by_keyboard____typing_goes_on_in_the_panel() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("a");

    window.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
    window.type_text("reset");
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();
    window.type_text("b");

    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("ab"));
}

#[test]
fn about____closed_with_a_key____typing_goes_on_in_the_panel() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.shell.program.name = "Historian".to_owned();
    window.click(EDITOR);
    window.type_text("a");

    press(&mut window, &[Key::F10, Key::ArrowLeft]);
    press(&mut window, &[Key::ArrowUp, Key::Enter]);
    window.wait();
    assert!(window.shows("Historian") && window.shows("pw.notes 0.1.0"));
    // Nothing else can be used meanwhile.
    window.key(Key::N, Modifiers::COMMAND);
    window.type_text("x");
    window.key(Key::Enter, Modifiers::NONE);
    window.wait();
    assert!(!window.shows("Historian"));
    window.type_text("b");

    assert_eq!(window.focused(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("ab"));
}

#[test]
fn about____window_closes____question_comes_first() {
    let mut window = window_with_modified_note(None);
    window.click_text("Help");
    window.click_text("About");
    window.wait();
    assert!(window.shows("Built on panework"));

    assert!(window.close());
    window.wait();

    assert!(!window.shows("Built on panework"));
    assert!(window.shows("Save the changes?"));
}

/// egui has fewer points for the same window if everything is larger. At 350 %, the window that the shell opens has 293
/// by 200.
#[rstest]
#[case::opened_before(false)]
#[case::opened_after(true)]
fn options____everything_very_large____can_be_made_smaller(#[case] opened_after: bool) {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    if !opened_after {
        window.key(Key::Comma, Modifiers::COMMAND);
        window.wait();
    }
    window.size = vec2(293.0, 200.0);
    window.ctx.set_zoom_factor(3.5);
    window.wait();
    if opened_after {
        window.key(Key::Comma, Modifiers::COMMAND);
        window.wait();
    }

    let screen = Rect::from_min_size(Pos2::ZERO, window.size);
    assert!(screen.contains(window.place("Smaller")));
    window.click_text("Smaller");

    assert_eq!(window.ctx.zoom_factor(), 3.4);
}

/// What the gate of phase 14 asks for, except for looking at it.
#[test]
fn options____pages_on_two_egui_versions____are_kept_and_change_the_panels() {
    let state = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    window.click(EDITOR);
    window.type_text("Coffee");
    window.command("search.open");
    window.type_text("coffee");
    let saved = |module: &str| {
        let file = state.path().join(format!("module-pw.{module}.state"));
        let saved = fs::read_to_string(file).unwrap_or_default();
        serde_json::from_str::<serde_json::Value>(&saved).unwrap_or_default()["settings"].clone()
    };
    let frames = |window: &Window, panel_id: &str| {
        let panel = window.shell.panels.created[panel_id].as_ref();
        panel.unwrap().frames()
    };

    window.key(Key::Comma, Modifiers::COMMAND);
    window.wait();
    window.choose_page("Notes");
    let before = frames(&window, "notes.main");
    // The right end of the slider.
    window.click(PAGE + vec2(103.0, 36.0));
    window.wait();
    assert!(frames(&window, "notes.main") > before);
    window.choose_page("Search");
    let before = frames(&window, "search.results");
    // The check box.
    window.click(PAGE + vec2(20.0, 18.0));
    window.wait();
    assert!(frames(&window, "search.results") > before);
    let window = window.restart();

    assert_eq!(saved("notes")["text_size"], 40);
    assert_eq!(saved("search")["match_case"], true);
    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
}

/// What a person does for the gate of phase 13, except for looking at it.
#[test]
fn historian____tags_to_csv____charts_are_back_after_a_restart() {
    let dir = TempDir::new().unwrap();
    let modules = ["source", "tags", "trend", "table"]
        .into_iter()
        .fold(ModulesDir::new(), ModulesDir::with_module);
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    let desktop = Desktop::default();
    for panel_id in ["tags.main", "table.main"] {
        window.shell.open_tab(panel_id.to_owned());
    }
    window.wait();

    // Two charts, one with a day.
    for chart in ["trend.chart#1", "trend.chart#2"] {
        window.command("trend.new");
        window.wait();
        let (tags, chart) = (window.panel("tags.main"), window.panel(chart));
        window.drag(tags.min + TAG, chart.center());
    }
    window.drag(
        window.panel("tags.main").min + TAG + vec2(0.0, 24.0),
        window.panel("trend.chart#2").center(),
    );
    let chart = window.panel("trend.chart#2").center() + vec2(0.0, 40.0);
    window.frame(vec![Event::PointerMoved(chart)]);
    window.frame(vec![wheel(-300.0)]);
    window.wait();
    window.click_text("File");
    window.click_text("Save values as CSV…");
    desktop.follow(&mut window);
    let csv = dir.path().join("values.csv");
    desktop.choose(&mut window, DialogChoice::File(csv.clone()));
    window.wait();

    let charts = |window: &Window| {
        window.shell.panels.catalogue.save();
        fs::read_to_string(dir.path().join("module-pw.trend.state")).unwrap()
    };
    let before = charts(&window);
    let tabs: Vec<String> = window.tabs().into_iter().map(str::to_owned).collect();
    assert_eq!(tabs.len(), 4);
    let mut window = window.restart();
    window.wait();

    let csv = fs::read_to_string(csv).unwrap();
    let header = csv.lines().next().unwrap();
    assert_eq!(
        header,
        "time,UTC offset,Line 1/Boiler/Pressure (bar),Line 1/Boiler/Temperature (°C)"
    );
    // More than the hour that a new chart shows.
    assert!(csv.lines().count() > 2 * 3600);
    assert_eq!(window.tabs(), tabs);
    assert_eq!(charts(&window), before);
    assert!(window.shows("Pressure and 1 more"));
}

/// The settings of the module `source` for a server that nobody has started.
const NO_SERVER: &str = r#"{
    "version": 1,
    "settings": { "origin": "postgres", "postgres": { "host": "127.0.0.1", "port": 1 } }
}"#;

#[test]
fn historian____no_database____charts_say_so_until_there_are_other_settings() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("module-pw.source.state"), NO_SERVER).unwrap();
    let modules = ["source", "tags"].into_iter();
    let modules = modules.fold(ModulesDir::new(), ModulesDir::with_module);
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.shell.open_tab("tags.main".to_owned());
    let has = |window: &mut Window, part: &str| {
        let texts = window.texts();
        texts.iter().any(|(text, _)| text.contains(part))
    };

    // In the status line of the shell. The panel is drawn by its module, so its texts are not known here. Windows takes
    // two seconds to say that nobody listens.
    window.wait_until(|window| has(window, "Historian: No connection to the database: "));
    let drawn = |window: &Window| {
        let panel = window.shell.panels.created["tags.main"].as_ref();
        panel.unwrap().frames()
    };
    let before = drawn(&window);
    window.key(Key::Comma, Modifiers::COMMAND);
    window.choose_page("Historian");
    // The first choice of the page, which are values that need no database.
    window.click(PAGE + vec2(20.0, 38.0));
    window.wait();

    assert!(!has(&mut window, "Historian: "));
    assert!(drawn(&window) > before);
    window.shell.panels.catalogue.save();
    let saved = fs::read_to_string(dir.path().join("module-pw.source.state")).unwrap();
    assert!(saved.contains(r#""origin":"calculated""#), "{saved}");
    // The rest is kept for the next time.
    assert!(saved.contains(r#""port":1,"#), "{saved}");
}

#[test]
fn draw____modules_that_start_with_the_shell____are_loaded_one_by_one_after_the_first_frame() {
    let start = |id: &str| {
        format!(
            r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 2, "start": true }}"#
        )
    };
    let modules = ModulesDir::new()
        .with_module_as("a", "crashy", &start("a"))
        .with_broken_library("b", &start("b"))
        .with_module_as("c", "crashy", &start("c"))
        .with_module("crashy");
    let mut window = Window::new(modules);
    let mut seen = Vec::new();

    for _ in 0..8 {
        let output = window.frame(vec![]);
        let catalogue = &window.shell.panels.catalogue;
        let loaded = ["a", "c", "pw.crashy"].map(|id| catalogue.is_loaded(id));
        let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        seen.push((loaded, catalogue.problems().len(), repaint_delay.is_zero()));
    }

    assert_eq!(seen[0], ([false, false, false], 0, true));
    assert_eq!(seen[1], ([true, false, false], 0, true));
    assert_eq!(seen[2], ([true, false, false], 1, true));
    assert_eq!(seen[3], ([true, true, false], 1, true));
    // Then the shell is idle, and nobody has needed the other module.
    assert_eq!(seen[7], ([true, true, false], 1, false));
}
