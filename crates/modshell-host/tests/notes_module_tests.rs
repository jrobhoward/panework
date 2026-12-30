//! Runs the real notes module in the host, without a window.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use egui::{
    CentralPanel, Context, CursorIcon, Event, FontData, FontDefinitions, FontFamily, FullOutput,
    Key, Modifiers, Pos2, RawInput, Rect, Shape, ViewportId, pos2, vec2,
};
use modshell_host::{HostError, Module, Panel};
use modshell_testing::{ModuleLibrary, button, click, copied, key, meshes, wheel};
use proptest::collection::vec;
use proptest::prelude::*;
use tempfile::TempDir;

/// In the editor of the notes module, right of its list.
const EDITOR: Pos2 = pos2(500.0, 200.0);

struct Shell {
    ctx: Context,
    panel: Panel,
    time: f64,
    modifiers: Modifiers,
    /// Runs the UI code twice in each frame, as egui sometimes does.
    two_passes: bool,
    focused: bool,
    hidden: bool,
    /// Pixels per point of the monitor.
    scale: f32,
    library: ModuleLibrary,
}

impl Shell {
    fn new(panel_id: &str) -> Self {
        let library = ModuleLibrary::build("notes");
        let ctx = Context::default();
        ctx.set_fonts(fonts());
        let module = Module::load(library.path(), &ctx).unwrap();
        Self {
            ctx,
            panel: Panel::new(module, panel_id),
            time: 0.0,
            modifiers: Modifiers::NONE,
            two_passes: false,
            focused: true,
            hidden: false,
            scale: 1.0,
            library,
        }
    }

    fn frame(&mut self, mut events: Vec<Event>) -> FullOutput {
        self.time += 1.0 / 60.0;
        if !events.is_empty() {
            events.insert(0, Event::ModifiersChanged(self.modifiers));
        }
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            time: Some(self.time),
            focused: self.focused,
            events,
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(self.scale);
        let two_passes = self.two_passes;
        let mut output = self.ctx.run_ui(input, |ui| {
            if !self.hidden {
                CentralPanel::default().show(ui, |ui| self.panel.show(ui));
            }
            if two_passes && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("test");
            }
        });
        assert_eq!(self.panel.error(), None);
        output.textures_delta.clear();
        output
    }

    fn click(&mut self, pos: Pos2) {
        for event in click(pos) {
            self.frame(vec![event]);
        }
        self.frame(vec![]);
    }

    fn key(&mut self, pressed: Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.frame(vec![key(pressed, true, modifiers)]);
        self.modifiers = Modifiers::NONE;
        self.frame(vec![key(pressed, false, modifiers)]);
    }

    /// How many pixels of its texture the text has per point, on average.
    fn sharpness(&self, output: &FullOutput) -> f32 {
        let textures = self.ctx.tex_manager();
        let mut densities = Vec::new();
        for clipped in &output.shapes {
            let Shape::Mesh(mesh) = &clipped.shape else {
                continue;
            };
            let [width, _] = textures.read().meta(mesh.texture_id).unwrap().resolution;
            for corners in mesh.indices.chunks(3) {
                let corners = [0, 1, 2].map(|i| mesh.vertices[corners[i] as usize]);
                let uv = Rect::from_points(&corners.map(|vertex| vertex.uv));
                let points = Rect::from_points(&corners.map(|vertex| vertex.pos));
                // Plain areas use a single pixel.
                if uv.width() * width as f32 > 3.0 {
                    densities.push(uv.width() * width as f32 / points.width());
                }
            }
        }
        densities.iter().sum::<f32>() / densities.len() as f32
    }

    /// The whole text of the editor, by way of the clipboard.
    fn text(&mut self) -> Option<String> {
        self.key(Key::A, Modifiers::COMMAND);
        copied(&self.frame(vec![Event::Copy]))
    }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let roboto = FontData::from_static(modshell_fonts::ROBOTO_REGULAR);
    fonts.font_data.insert("Roboto".into(), Arc::new(roboto));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["Roboto".into()]);
    }
    fonts
}

#[test]
fn panel____module_draws____paints_meshes_inside_panel() {
    let mut shell = Shell::new("notes.main");

    let output = shell.frame(vec![]);

    let meshes: Vec<Rect> = output
        .shapes
        .iter()
        .filter(|clipped| matches!(clipped.shape, Shape::Mesh(_)))
        .map(|clipped| clipped.clip_rect)
        .collect();
    let window = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
    assert!(!meshes.is_empty());
    assert!(meshes.iter().all(|clip| window.contains_rect(*clip)));
}

#[test]
fn panel____typing____edits_text_in_module() {
    let mut shell = Shell::new("notes.main");
    shell.click(EDITOR);

    shell.frame(vec![Event::Text("héllo".into())]);
    shell.key(Key::Enter, Modifiers::NONE);
    shell.frame(vec![Event::Paste("wörld".into())]);
    shell.key(Key::ArrowLeft, Modifiers::NONE);
    shell.key(Key::Backspace, Modifiers::NONE);

    assert_eq!(shell.text().as_deref(), Some("héllo\nwörd"));
}

#[test]
fn panel____drag_out_of_window____selects_text_to_copy() {
    let mut shell = Shell::new("notes.main");
    shell.click(EDITOR);
    shell.frame(vec![Event::Text("one two".into())]);
    let start = pos2(EDITOR.x, 25.0);
    let end = pos2(-20.0, 25.0);

    for _ in 0..2 {
        shell.frame(vec![Event::PointerMoved(start)]);
    }
    // Pressing right of the text puts the cursor at its end.
    shell.frame(vec![button(start, true)]);
    shell.frame(vec![Event::PointerMoved(end)]);
    shell.frame(vec![button(end, false)]);
    let output = shell.frame(vec![Event::Copy]);

    assert_eq!(copied(&output).as_deref(), Some("one two"));
}

#[test]
fn panel____wheel____scrolls_only_under_pointer() {
    let mut shell = Shell::new("notes.main");
    shell.click(EDITOR);
    let lines: Vec<String> = (0..200).map(|line| format!("line {line}")).collect();
    shell.frame(vec![Event::Paste(lines.join("\n"))]);
    // The cursor blinks while the panel has the focus, which would change the meshes too.
    shell.focused = false;
    let mut meshes_after = |events| {
        shell.frame(events);
        for _ in 0..60 {
            shell.frame(vec![]);
        }
        meshes(&shell.frame(vec![]))
    };

    let before = meshes_after(vec![]);
    let over_editor = meshes_after(vec![wheel(-100.0)]);
    let outside = meshes_after(vec![Event::PointerGone]);
    let not_scrolled = meshes_after(vec![wheel(-100.0)]);

    assert_ne!(before, over_editor);
    assert_eq!(outside, not_scrolled);
}

#[test]
fn panel____not_clicked____ignores_typing() {
    let mut shell = Shell::new("notes.main");
    shell.frame(vec![]);

    shell.frame(vec![Event::Text("lost".into())]);

    assert_eq!(shell.text(), None);
    shell.click(EDITOR);
    assert_eq!(shell.text(), None);
}

#[test]
fn panel____input_method____composes_and_places_window() {
    let mut shell = Shell::new("notes.main");
    shell.click(EDITOR);

    let preedit = Event::Ime(egui::ImeEvent::Preedit {
        text: "か".into(),
        active_range_chars: None,
    });
    let output = shell.frame(vec![preedit]);
    shell.frame(vec![Event::Ime(egui::ImeEvent::Commit("漢".into()))]);

    let ime = output.platform_output.ime.unwrap();
    // The shell's margin and the module's are 8 points each. Without the panel's offset, the text
    // would start above 16 points.
    assert!(ime.rect.min.y > 16.0, "{ime:?}");
    assert!(ime.rect.min.y < EDITOR.y, "{ime:?}");
    assert!(ime.cursor_rect.intersects(ime.rect), "{ime:?}");
    assert_eq!(shell.text().as_deref(), Some("漢"));
}

#[test]
fn panel____two_passes____handles_events_once() {
    let mut shell = Shell::new("notes.main");
    shell.click(EDITOR);
    shell.two_passes = true;

    let output = shell.frame(vec![Event::Text("x".into())]);
    shell.two_passes = false;

    assert_eq!(output.platform_output.num_completed_passes, 2);
    assert!(
        output
            .shapes
            .iter()
            .any(|clipped| matches!(clipped.shape, Shape::Mesh(_)))
    );
    assert_eq!(shell.text().as_deref(), Some("x"));
}

#[test]
fn panel____pointer_over_editor____shows_text_cursor() {
    let mut shell = Shell::new("notes.main");
    for _ in 0..3 {
        shell.frame(vec![Event::PointerMoved(EDITOR)]);
    }

    let output = shell.frame(vec![]);

    assert_eq!(output.platform_output.cursor_icon, CursorIcon::Text);
}

#[test]
fn panel____other_scaling____draws_sharp_text() {
    let mut shell = Shell::new("notes.main");
    shell.click(EDITOR);
    shell.frame(vec![Event::Text("abc".to_owned())]);
    let before = shell.frame(vec![]);
    let sharpness_before = shell.sharpness(&before);

    // Like moving the window to a monitor with another scaling, and back.
    shell.scale = 2.0;
    shell.frame(vec![]);
    let after = shell.frame(vec![]);
    let sharpness_after = shell.sharpness(&after);
    shell.frame(vec![Event::Text("d".to_owned())]);
    shell.scale = 1.0;
    shell.frame(vec![]);

    assert!((sharpness_before - 1.0).abs() < 0.1, "{sharpness_before}");
    assert!((sharpness_after - 2.0).abs() < 0.1, "{sharpness_after}");
    assert_eq!(shell.text().as_deref(), Some("abcd"));
}

#[test]
fn panel____no_input____goes_idle() {
    let mut shell = Shell::new("notes.main");
    // One second, for egui's animations to finish.
    for _ in 0..60 {
        shell.frame(vec![]);
    }

    let output = shell.frame(vec![]);

    let delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    assert_eq!(delay, Duration::MAX);
}

#[test]
fn load____same_file_twice____is_refused() {
    let shell = Shell::new("notes.main");

    let second = Module::load(shell.library.path(), &shell.ctx);

    assert!(matches!(second, Err(HostError::Load { .. })), "{second:?}");
}

#[test]
fn load____not_a_library____is_an_error() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("broken");
    fs::write(&path, "not a library").unwrap();

    let broken = Module::load(&path, &Context::default());
    let missing = Module::load(&dir.path().join("missing"), &Context::default());

    assert!(matches!(broken, Err(HostError::Load { .. })));
    assert!(matches!(missing, Err(HostError::Load { .. })));
}

/// Something a user does. Numbers pick a place in the window or a key.
fn action() -> impl Strategy<Value = (u8, u16, u16)> {
    (0..6_u8, 0..800_u16, 0..600_u16)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1))]

    /// What is on the screen after some input is what the module would draw now.
    #[test]
    fn panel____any_input____never_shows_old_content(actions in vec(action(), 400)) {
        let mut shell = Shell::new("notes.main");
        for (index, (kind, x, y)) in actions.into_iter().enumerate() {
            let pos = pos2(x.into(), y.into());
            match kind {
                0 => drop(shell.frame(vec![Event::PointerMoved(pos)])),
                1 => shell.click(pos),
                2 => shell.key(Key::Enter, Modifiers::NONE),
                3 => drop(shell.frame(vec![Event::Text(format!("{x} "))])),
                // The buttons for a new note and for deleting one.
                4 => shell.click(pos2(f32::from(x % 120), 18.0)),
                _ => drop(shell.frame(vec![wheel(f32::from(y) - 300.0)])),
            }
            if index % 10 != 9 {
                continue;
            }
            // Without the focus, the text cursor does not blink.
            shell.focused = false;
            for _ in 0..90 {
                shell.frame(vec![]);
            }
            let drawn = shell.panel.frames();
            let shown = meshes(&shell.frame(vec![]));
            prop_assert_eq!(shell.panel.frames(), drawn);
            // A panel that was hidden is always drawn again.
            shell.hidden = true;
            shell.frame(vec![]);
            shell.hidden = false;
            let fresh = meshes(&shell.frame(vec![]));
            prop_assert_eq!(shell.panel.frames(), drawn + 1);
            prop_assert!(shown == fresh, "old content after action {}", index);
            shell.focused = true;
        }
    }
}
