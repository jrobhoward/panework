//! When modules are asked to draw, and when their last frame is shown again. The modules are instances of
//! `crashy`.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::thread;
use std::time::{Duration, Instant};

use egui::{Context, Event, FullOutput, Pos2, RawInput, Rect, Shape, Theme, UiBuilder, pos2, vec2};
use modshell_host::{Catalogue, Panel, Trust};
use modshell_testing::{ModulesDir, click, meshes};
use rstest::rstest;

const ONE: &str = r#"{ "manifest_version": 1, "id": "one", "version": "1.0.0", "abi": 1,
    "contributes": {
        "commands": [
            { "id": "one.animate", "title": "A" },
            { "id": "one.slow", "title": "S" },
            { "id": "one.later", "title": "L" },
            { "id": "one.picture", "title": "P" },
            { "id": "one.panic", "title": "X" }
        ],
        "panels": [
            { "id": "one.a", "title": "A" }, { "id": "one.b", "title": "B" },
            { "id": "one.copies", "title": "C", "many": true }
        ]
    } }"#;
const TWO: &str = r#"{ "manifest_version": 1, "id": "two", "version": "1.0.0", "abi": 1,
    "contributes": { "panels": [{ "id": "two.a", "title": "A" }] } }"#;

const WIDTH: f32 = 300.0;
/// Buttons in the first panel.
const CRASH: Pos2 = pos2(25.0, 50.0);
const CALL_ITSELF: Pos2 = pos2(25.0, 71.0);

/// Three panels side by side: `one.a`, `one.b` and `two.a`.
struct Window {
    ctx: Context,
    catalogue: Catalogue,
    panels: Vec<Panel>,
    time: f64,
    top: f32,
    focused: bool,
    scale: f32,
    height: f32,
    _modules: ModulesDir,
}

impl Window {
    /// After the first frames, so that nothing wants to draw any more.
    fn new() -> Self {
        let modules = ModulesDir::new()
            .with_module_as("one", "crashy", ONE)
            .with_module_as("two", "crashy", TWO);
        let ctx = Context::default();
        let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, None);
        let panels = ["one.a", "one.b", "two.a"].map(|id| catalogue.create_panel(id).unwrap());
        let mut window = Self {
            ctx,
            catalogue,
            panels: panels.into(),
            time: 0.0,
            top: 0.0,
            focused: true,
            scale: 1.0,
            height: 400.0,
            _modules: modules,
        };
        window.settle();
        window
    }

    fn settle(&mut self) {
        for _ in 0..60 {
            self.frame(vec![]);
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.frame_of(&[0, 1, 2], events)
    }

    /// A frame that shows only these panels.
    fn frame_of(&mut self, shown: &[u8], events: Vec<Event>) -> FullOutput {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(3.0 * WIDTH, 400.0))),
            time: Some(self.time),
            focused: self.focused,
            events,
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(self.scale);
        let mut output = self.ctx.run_ui(input, |ui| {
            for index in shown {
                let min = pos2(f32::from(*index) * WIDTH, self.top);
                let rect = Rect::from_min_size(min, vec2(WIDTH, self.height));
                let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
                self.panels[usize::from(*index)].show(&mut ui);
            }
        });
        output.textures_delta.clear();
        self.catalogue.deliver_changes();
        output
    }

    fn click(&mut self, pos: Pos2) {
        for event in click(pos) {
            self.frame(vec![event]);
        }
    }

    /// Frames that the modules have drawn, for each panel.
    fn frames(&self) -> [u64; 3] {
        [0, 1, 2].map(|index| self.panels[index].frames())
    }

    /// How many frames each panel has drawn since `before`.
    fn drawn_since(&self, before: [u64; 3]) -> [u64; 3] {
        let now = self.frames();
        [0, 1, 2].map(|index| now[index] - before[index])
    }
}

#[test]
fn show____nothing_happens____shows_the_last_frame_again() {
    let mut window = Window::new();
    let first = window.frame(vec![]);
    let before = window.frames();

    let second = window.frame(vec![]);

    assert_eq!(window.drawn_since(before), [0, 0, 0]);
    assert!(!meshes(&first).is_empty());
    assert_eq!(meshes(&first), meshes(&second));
}

#[test]
fn show____other_module_animates____is_not_drawn_again() {
    let mut window = Window::new();
    window.catalogue.run_command("one.animate").unwrap();
    window.frame(vec![]);
    let before = window.frames();

    for _ in 0..50 {
        window.frame(vec![]);
    }

    assert_eq!(window.drawn_since(before), [50, 50, 0]);
}

#[test]
fn show____pointer_moves_over_one____draws_only_its_module() {
    let mut window = Window::new();
    let before = window.frames();

    window.frame(vec![Event::PointerMoved(pos2(2.5 * WIDTH, 300.0))]);
    window.settle();

    let drawn = window.drawn_since(before);
    assert_eq!(drawn[..2], [0, 0]);
    assert!(drawn[2] > 0);
}

#[test]
fn show____input_in_other_panel_of_the_module____follows() {
    let mut window = Window::new();
    let before = meshes(&window.frame_of(&[1], vec![]));
    window.settle();

    window.click(CALL_ITSELF);
    window.settle();

    // The answer of the shell is shown in both.
    let after = meshes(&window.frame_of(&[1], vec![]));
    assert_ne!(before, after);
}

#[test]
fn show____panel_of_the_module_panics____all_of_them_say_so() {
    let mut window = Window::new();

    window.click(CRASH);
    window.settle();

    let failed = [0, 1, 2].map(|index| window.panels[index].error().is_some());
    assert_eq!(failed, [true, true, false]);
}

#[test]
fn show____command_panics____panels_say_so() {
    let mut window = Window::new();

    window.catalogue.run_command("one.panic").unwrap_err();
    window.frame(vec![]);

    assert!(window.panels[0].error().is_some());
}

#[rstest]
#[case::saved(|catalogue: &Catalogue| catalogue.save_panel("one.a").unwrap())]
#[case::closed(|catalogue: &Catalogue| catalogue.close_panel("one.copies#1"))]
fn show____panel_is_saved_or_closed____all_of_the_module_are_drawn_again(
    #[case] call: fn(&Catalogue),
) {
    let mut window = Window::new();
    let before = window.frames();

    call(&window.catalogue);
    window.frame(vec![]);

    assert_eq!(window.drawn_since(before), [1, 1, 0]);
}

#[test]
fn frame_time____module_is_slow____says_so_for_its_panels() {
    let mut window = Window::new();
    window.catalogue.run_command("one.animate").unwrap();
    window.catalogue.run_command("one.slow").unwrap();

    for _ in 0..16 {
        window.frame(vec![]);
    }

    for panel in &window.panels[..2] {
        assert!(panel.frame_time().unwrap() >= Duration::from_millis(20));
    }
}

#[test]
fn show____thread_asks_for_a_redraw____is_drawn_again() {
    let mut window = Window::new();
    window.catalogue.run_command("one.later").unwrap();
    window.frame(vec![]);
    window.frame(vec![]);
    let before = window.frames();

    let start = Instant::now();
    while !window.ctx.has_requested_repaint() {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(5));
    }
    window.frame(vec![]);

    assert_eq!(window.drawn_since(before), [1, 1, 0]);
}

#[test]
fn show____size_changes____is_drawn_again() {
    let mut window = Window::new();
    let before = window.frames();

    window.height = 350.0;
    window.frame(vec![]);

    assert_eq!(window.drawn_since(before), [1, 1, 1]);
}

#[test]
fn show____place_changes____moves_along() {
    let mut window = Window::new();
    let highest = |output: &FullOutput| {
        let meshes = meshes(output);
        let tops = meshes.iter().map(|mesh| mesh.visual_bounding_rect().top());
        tops.fold(f32::INFINITY, f32::min)
    };
    let before = highest(&window.frame(vec![]));

    window.top = 30.0;
    let after = highest(&window.frame(vec![]));

    assert_eq!(after - before, 30.0);
}

#[test]
fn show____theme_or_scaling_changes____is_drawn_again() {
    let mut window = Window::new();
    let dark = window.ctx.theme() == Theme::Dark;
    let before = window.frames();

    window
        .ctx
        .set_theme(if dark { Theme::Light } else { Theme::Dark });
    window.frame(vec![]);
    assert!(window.drawn_since(before).iter().all(|drawn| *drawn > 0));
    window.settle();
    let before = window.frames();
    window.scale = 2.0;
    window.frame(vec![]);

    assert!(window.drawn_since(before).iter().all(|drawn| *drawn > 0));
}

#[test]
fn show____window_loses_the_focus____draws_only_the_focused_panel() {
    let mut window = Window::new();
    window.click(CALL_ITSELF);
    window.settle();
    let before = window.frames();

    window.focused = false;
    window.frame(vec![]);

    assert_eq!(window.drawn_since(before), [1, 0, 0]);
}

#[test]
fn show____was_hidden____is_drawn_again() {
    let mut window = Window::new();
    let before = window.frames();

    window.frame_of(&[0, 1], vec![]);
    window.frame(vec![]);

    assert_eq!(window.drawn_since(before), [0, 0, 1]);
}

#[test]
fn show____texture_was_freed____is_kept_while_the_frame_is_shown() {
    let mut window = Window::new();
    let before = window.frames();
    window.catalogue.run_command("one.picture").unwrap();
    window.frame_of(&[0], vec![]);

    let output = window.frame_of(&[0], vec![]);

    assert_eq!(window.drawn_since(before)[0], 1);
    let textures = window.ctx.tex_manager();
    let missing = output.shapes.iter().filter(|clipped| match &clipped.shape {
        Shape::Mesh(mesh) => textures.read().meta(mesh.texture_id).is_none(),
        _ => false,
    });
    assert_eq!(missing.count(), 0);
}
