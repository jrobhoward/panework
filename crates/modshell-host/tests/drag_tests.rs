//! Dragging from one panel to another. The modules are instances of `crashy`, whose saved state says what
//! happened to them last.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;

use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, UiBuilder, pos2, vec2};
use modshell_host::{Catalogue, Panel, StateDir, Trust};
use modshell_testing::{ModulesDir, button, dropped_file, hovered_file, key};
use tempfile::TempDir;

const WIDTH: f32 = 300.0;
/// The button "Drag me" in the first panel.
const HANDLE: Pos2 = pos2(25.0, 92.0);
/// In the second panel, which belongs to the other module.
const TARGET: Pos2 = pos2(WIDTH + 100.0, 250.0);
/// In no panel.
const OUTSIDE: Pos2 = pos2(2.0 * WIDTH + 50.0, 250.0);

const DROPPED: &str = r#"dropped "a text""#;
const ACCEPTED: &str = "the drag ended, accepted: true";
const REFUSED: &str = "the drag ended, accepted: false";

/// The panel of the module `from`, beside that of the module `to`.
struct Window {
    ctx: Context,
    catalogue: Catalogue,
    panels: [Panel; 2],
    shown: [bool; 2],
    /// Whether egui runs each frame twice.
    two_passes: bool,
    /// Files that are held over the window, and those dropped in the next frame.
    held: Vec<&'static str>,
    dropped: Vec<&'static str>,
    time: f64,
    state: TempDir,
    _modules: ModulesDir,
}

impl Window {
    fn new() -> Self {
        let manifest = |id: &str| {
            let command = |name| format!(r#"{{ "id": "{id}.{name}", "title": "T" }}"#);
            let commands = ["panic", "panic-on-drop", "drag-other"].map(command);
            format!(
                r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1,
                    "contributes": {{
                        "commands": [{}],
                        "panels": [{{ "id": "{id}.main", "title": "T" }}]
                    }} }}"#,
                commands.join(",")
            )
        };
        let modules = ModulesDir::new()
            .with_module_as("from", "crashy", &manifest("from"))
            .with_module_as("to", "crashy", &manifest("to"));
        let state = TempDir::new().unwrap();
        let ctx = Context::default();
        let state_dir = Some(StateDir::new(state.path()));
        let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, state_dir);
        let panels = ["from.main", "to.main"].map(|id| catalogue.create_panel(id).unwrap());
        let mut window = Self {
            ctx,
            catalogue,
            panels,
            shown: [true, true],
            two_passes: false,
            held: Vec::new(),
            dropped: Vec::new(),
            time: 0.0,
            state,
            _modules: modules,
        };
        window.settle();
        window
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.frame(vec![]);
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(3.0 * WIDTH, 400.0))),
            time: Some(self.time),
            focused: true,
            events,
            hovered_files: self.held.iter().map(|f| hovered_file(f.as_ref())).collect(),
            dropped_files: self
                .dropped
                .drain(..)
                .map(|f| dropped_file(f.as_ref()))
                .collect(),
            ..RawInput::default()
        };
        let output = self.ctx.run_ui(input, |ui| {
            if self.two_passes && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("test");
            }
            self.catalogue.find_dragged_files();
            for (left, (panel, shown)) in [0.0, WIDTH]
                .into_iter()
                .zip(self.panels.iter_mut().zip(self.shown))
            {
                let rect = Rect::from_min_size(pos2(left, 0.0), vec2(WIDTH, 400.0));
                if shown {
                    panel.show(&mut ui.new_child(UiBuilder::new().max_rect(rect)));
                }
            }
            self.catalogue.show_drag();
        });
        output.drop_without_applying_deltas();
        self.catalogue.deliver_changes();
    }

    fn move_to(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
    }

    /// Presses the button on the handle, and moves the pointer enough to drag.
    fn drag(&mut self) {
        self.move_to(HANDLE);
        self.frame(vec![button(HANDLE, true)]);
        self.move_to(HANDLE + vec2(20.0, 0.0));
        self.move_to(HANDLE + vec2(40.0, 0.0));
        assert_eq!(self.answer("from"), "done");
    }

    /// Lets go, and waits until everything has happened.
    fn release(&mut self, pos: Pos2) {
        self.frame(vec![button(pos, false)]);
        self.settle();
    }

    /// What happened to the module last.
    fn answer(&self, module: &str) -> String {
        self.catalogue.save();
        let file = self.state.path().join(format!("module-{module}.state"));
        fs::read_to_string(file).unwrap_or_default()
    }

    fn answers(&self) -> [String; 2] {
        ["from", "to"].map(|module| self.answer(module))
    }
}

#[test]
fn drag____dropped_on_other_module____arrives_once() {
    let mut window = Window::new();
    window.drag();

    window.move_to(TARGET);
    window.move_to(TARGET + vec2(5.0, 0.0));
    assert_eq!(window.answer("to"), "");
    window.release(TARGET + vec2(5.0, 0.0));

    assert_eq!(window.answers(), [ACCEPTED, DROPPED]);
}

#[test]
fn drag____moved_and_dropped_in_one_frame____arrives() {
    let mut window = Window::new();
    window.drag();

    window.frame(vec![Event::PointerMoved(TARGET), button(TARGET, false)]);
    window.settle();

    assert_eq!(window.answers(), [ACCEPTED, DROPPED]);
}

#[test]
fn drag____frames_have_two_passes____arrives_once() {
    let mut window = Window::new();
    window.two_passes = true;
    window.drag();

    window.move_to(TARGET);
    window.release(TARGET);

    assert_eq!(window.answers(), [ACCEPTED, DROPPED]);
}

#[test]
fn drag____again_afterwards____works() {
    let mut window = Window::new();
    window.drag();
    window.release(OUTSIDE);

    window.drag();
    window.move_to(TARGET);
    window.release(TARGET);

    assert_eq!(window.answers(), [ACCEPTED, DROPPED]);
}

#[test]
fn drag____let_go_outside_of_panels____is_refused() {
    let mut window = Window::new();
    window.drag();

    window.move_to(TARGET);
    window.move_to(OUTSIDE);
    window.release(OUTSIDE);

    assert_eq!(window.answers(), [REFUSED, ""]);
}

#[test]
fn drag____kind_is_not_accepted____is_refused() {
    let mut window = Window::new();
    window.catalogue.run_command("from.drag-other").unwrap();
    window.drag();

    window.move_to(TARGET);
    window.release(TARGET);

    assert_eq!(window.answers(), [REFUSED, ""]);
}

#[test]
fn drag____escape_or_pointer_leaves____ends_at_once() {
    let escape = vec![key(Key::Escape, true, Modifiers::NONE)];
    for event in [escape, vec![Event::PointerGone]] {
        let mut window = Window::new();
        window.drag();
        window.move_to(TARGET);

        window.frame(event);
        assert_eq!(window.answer("from"), REFUSED);
        // The button is still down.
        window.move_to(TARGET);
        window.release(TARGET);

        assert_eq!(window.answers(), [REFUSED, ""]);
    }
}

#[test]
fn drag____source_panel_closes____ends() {
    let mut window = Window::new();
    window.drag();
    window.move_to(TARGET);

    window.shown = [false, true];
    window.move_to(TARGET);
    window.release(TARGET);

    assert_eq!(window.answers(), [REFUSED, ""]);
}

#[test]
fn drag____source_fails____ends_and_target_goes_on() {
    let mut window = Window::new();
    window.drag();
    window.move_to(TARGET);

    window.catalogue.run_command("from.panic").unwrap_err();
    window.move_to(TARGET);
    window.move_to(TARGET);
    window.release(TARGET);

    assert!(window.panels[0].error().is_some());
    assert_eq!(window.answer("to"), "");
    assert!(window.panels[1].error().is_none());
}

#[test]
fn drag____target_panel_closes_before_the_drop____is_refused() {
    let mut window = Window::new();
    window.drag();
    window.move_to(TARGET);

    window.frame(vec![button(TARGET, false)]);
    window.shown = [true, false];
    window.settle();

    assert_eq!(window.answers(), [REFUSED, ""]);
}

#[test]
fn drag____target_panics_on_the_drop____source_goes_on() {
    let mut window = Window::new();
    window.catalogue.run_command("to.panic-on-drop").unwrap();
    window.drag();

    window.move_to(TARGET);
    window.release(TARGET);

    assert!(window.panels[1].error().is_some());
    assert_eq!(window.answer("from"), REFUSED);
    window.drag();
    window.release(OUTSIDE);
    assert!(window.panels[0].error().is_none());
}

#[test]
fn drag____leaves_a_panel____it_is_drawn_without_the_highlight() {
    let mut window = Window::new();
    window.drag();
    let before = window.panels[1].frames();

    window.move_to(TARGET);
    let hovered = window.panels[1].frames();
    // Nothing moves, so nothing is drawn.
    window.settle();
    let settled = window.panels[1].frames();
    window.frame(vec![]);
    assert_eq!(window.panels[1].frames(), settled);
    window.move_to(OUTSIDE);

    assert_eq!(hovered, before + 1);
    assert_eq!(window.panels[1].frames(), settled + 1);
}

#[test]
fn files____dropped_on_a_panel____arrive_as_paths_once() {
    for two_passes in [false, true] {
        let mut window = Window::new();
        window.two_passes = two_passes;
        window.held = vec!["/a/b.txt"];
        window.move_to(TARGET);
        window.settle();
        // No path is known until they are dropped.
        assert_eq!(window.answers(), ["", ""]);

        window.held.clear();
        window.dropped = vec!["/a/b.txt"];
        window.settle();

        assert_eq!(window.answers(), ["", r#"dropped "/a/b.txt""#]);
    }
}

#[test]
fn files____dropped_in_the_first_frame____arrive() {
    let mut window = Window::new();

    window.dropped = vec!["/a", "/b"];
    window.move_to(TARGET);
    window.settle();

    assert_eq!(window.answers(), ["", r#"dropped "/a""#]);
}

#[test]
fn files____dragged_out_again____are_not_dropped() {
    let mut window = Window::new();
    window.held = vec!["/a"];
    window.move_to(TARGET);

    window.held.clear();
    window.settle();

    assert_eq!(window.answers(), ["", ""]);
    // Nothing is left that would be in the way.
    window.drag();
    window.move_to(TARGET);
    window.release(TARGET);
    assert_eq!(window.answers(), [ACCEPTED, DROPPED]);
}

#[test]
fn files____pointer_not_in_a_panel____are_ignored() {
    for event in [Event::PointerMoved(OUTSIDE), Event::PointerGone] {
        let mut window = Window::new();
        window.move_to(TARGET);

        window.dropped = vec!["/a"];
        window.frame(vec![event]);
        window.settle();

        assert_eq!(window.answers(), ["", ""]);
    }
}

#[test]
fn files____target_panics____others_go_on() {
    let mut window = Window::new();
    window.catalogue.run_command("to.panic-on-drop").unwrap();

    window.dropped = vec!["/a"];
    window.move_to(TARGET);
    window.settle();

    assert!(window.panels[1].error().is_some());
    assert!(window.panels[0].error().is_none());
}

#[test]
fn files____held____egui_draws_on_so_the_pointer_can_be_followed() {
    let asks_for_frames = |held| {
        let mut window = Window::new();
        window.held = held;
        // A panel that accepts them may ask for frames itself.
        window.move_to(OUTSIDE);
        for _ in 0..5 {
            window.settle();
        }
        window.ctx.has_requested_repaint()
    };

    assert!(!asks_for_frames(vec![]));
    assert!(asks_for_frames(vec!["/a"]));
}

#[test]
fn files____held_and_dropped_in_one_frame____arrive() {
    let mut window = Window::new();
    window.move_to(TARGET);

    window.held = vec!["/a"];
    window.dropped = vec!["/a"];
    window.frame(vec![]);
    window.held.clear();
    window.settle();

    assert_eq!(window.answers(), ["", r#"dropped "/a""#]);
}
