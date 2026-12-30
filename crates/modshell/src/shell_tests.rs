#![allow(non_snake_case)]

use std::fs;
use std::path::Path;
use std::time::Duration;

use egui::epaint::text::MissingGlyphPolicy;
use egui::{Event, FullOutput, Pos2, RawInput, Rect, Shape, TextStyle, ViewportId, pos2, vec2};
use egui_dock::{NodePath, TabInsert};
use modshell_host::Trust;
use modshell_testing::{
    ModulesDir, button, click, copied, dropped_file, hovered_file, key, meshes,
};

use tempfile::TempDir;

use super::*;

/// In the editor of the notes module, in the upper panel.
const EDITOR: Pos2 = pos2(500.0, 150.0);
/// In the lower panel's text field, on the module with the other egui version.
const SEARCH: Pos2 = pos2(300.0, 440.0);

/// Height of the menu bar.
const MENU_BAR: f32 = 24.0;

/// Where the panels meet: below the menu bar, both share the rest of the window.
fn split_height() -> f32 {
    MENU_BAR + (600.0 - MENU_BAR) * ABOVE_BOTTOM
}

/// The shell without a window.
struct Window {
    ctx: Context,
    shell: Shell,
    time: f64,
    modules: ModulesDir,
}

impl Window {
    fn new(modules: ModulesDir) -> Self {
        Self::with_state(modules, None)
    }

    fn with_state(modules: ModulesDir, state: Option<StateDir>) -> Self {
        let ctx = Context::default();
        // So that tests fail when the shell shows a character that the font lacks.
        ctx.set_missing_glyph_policy(MissingGlyphPolicy::Panic);
        let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, state.clone());
        let mut shell = Shell::new(&ctx, catalogue, state);
        // Tests must not depend on how busy the computer is.
        shell.slow_frame = Duration::MAX;
        Self {
            shell,
            ctx,
            time: 0.0,
            modules,
        }
    }

    /// Saves everything and starts again with the same modules.
    fn restart(mut self) -> Self {
        self.shell.on_exit(None);
        let state = self.shell.state.clone();
        Self::with_state(self.modules, state)
    }

    /// With the panels of both modules open.
    fn with_both_modules() -> Self {
        let modules = ModulesDir::new().with_module("notes").with_module("search");
        let mut window = Self::new(modules);
        window.shell.open_tab("search.results".to_owned());
        window
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            time: Some(self.time),
            focused: true,
            events,
            ..RawInput::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| self.shell.draw(ui));
        output.textures_delta.clear();
        for (id, panel) in &self.shell.panels.created {
            match panel {
                // This one is there to fail.
                Ok(panel) if id != "crashy.main" => assert_eq!(panel.error(), None),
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
        let texts = self.texts();
        let found = texts.iter().find(|(shown, _)| shown == text);
        let Some((_, rect)) = found else {
            panic!("{text:?} should be one of {texts:?}");
        };
        self.click(rect.center());
    }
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
    let manifest = r#"{ "manifest_version": 1, "id": "broken", "version": "1.0.0", "abi": 1,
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
    assert!(window.is_loaded("modshell.notes"));
    assert!(!window.is_loaded("modshell.search"));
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
    assert!(
        !shown.contains(&"Edit") && !shown.contains(&"Search"),
        "{shown:?}"
    );
}

#[test]
fn menu____command_with_panel____loads_module_and_focuses_field() {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::new(modules);

    window.click_text("Edit");
    assert!(!window.is_loaded("modshell.search"));
    window.click_text("Find");
    window.type_text("kaffe");

    assert!(window.is_loaded("modshell.search"));
    assert_eq!(window.focused(), ["search.results"]);
    assert_eq!(window.text().as_deref(), Some("kaffe"));
}

#[test]
fn menu____new_note____is_typed_into_at_once() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("first");

    window.click_text("File");
    window.click_text("New note");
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
    let manifest = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 1,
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
const RESULT: Pos2 = pos2(40.0, 484.0);

#[test]
fn search____result_clicked____opens_the_note() {
    let mut window = Window::with_both_modules();
    window.click(EDITOR);
    window.type_text("apples");
    window.click_text("File");
    window.click_text("New note");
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

    window.click_text("File");
    window.click_text("New note");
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

    assert!(window.is_loaded("modshell.notes"));
}

#[test]
fn start____notes_missing____search_is_a_problem() {
    let mut window = Window::new(ModulesDir::new().with_module("search"));

    assert!(window.shows("Problems (1)"));
    assert!(!window.shows("Edit"));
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
    window.click_text("File");
    window.click_text("New note");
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
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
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
        let manifest = r#"{ "manifest_version": 1, "id": "other", "version": "1.0.0", "abi": 1,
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
    window.choose("File", "New note");
    window.type_text("pears");

    window.choose("File", "Delete note");
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("apples"));
    window.choose("File", "Delete note");
    assert!(!window.can_delete());
    window.choose("File", "Delete note");
    window.choose("File", "New note");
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
    window.choose("File", "New note");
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
    window.click(pos2(30.0, 458.0));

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
    window.click_text("Find");
    window.frame(vec![]);

    let mut window = window.restart();
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main", "search.results"]);
    window.click(EDITOR);
    assert_eq!(window.text().as_deref(), Some("kept"));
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
    assert!(!window.is_loaded("modshell.notes"));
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

    let saved = state.read("module-modshell.notes.state").unwrap().unwrap();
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
            ui.label(egui::RichText::new("Aa 09 héllo ß Ω Ж … – €").text_style(style));
        }
    });

    assert!(!output.shapes.is_empty());
    output.drop_without_applying_deltas();
}
