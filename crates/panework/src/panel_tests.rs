#![allow(non_snake_case)]

use std::f32::consts::TAU;

use pw_abi::{CANVAS_BIT, UiEvent, UiOutput, button, cursor, modifier, touch_phase};

use crate::egui::{CentralPanel, FontId, Key, Rect, TextEdit, TextureId, pos2, vec2};

use super::*;

fn input(events: Vec<UiEvent>) -> FrameIn {
    FrameIn {
        panel_id: "test".into(),
        size: [300.0, 200.0],
        pixels_per_point: 2.0,
        time: 0.0,
        focused: true,
        dark_mode: true,
        modifiers: 0,
        max_texture_side: 2048,
        events,
    }
}

fn label(ui: &mut Ui) {
    CentralPanel::default().show(ui, |ui| ui.label("Hello"));
}

#[test]
fn run____first_frame____sends_whole_font_texture_before_using_it() {
    let mut panel = PanelContext::new();

    let frame = panel.run(input(vec![]), label);

    let whole: Vec<u64> = frame
        .textures_set
        .iter()
        .filter(|patch| patch.pos.is_none())
        .map(|patch| patch.id)
        .collect();
    assert!(!frame.primitives.is_empty());
    assert!(
        frame
            .primitives
            .iter()
            .all(|primitive| whole.contains(&primitive.texture_id))
    );
}

/// Draws one frame, in which `look` gets the fonts.
fn with_fonts<R>(mut look: impl FnMut(&mut Ui) -> R) -> R {
    let mut result = None;
    PanelContext::new().run(input(vec![]), |ui| result = Some(look(ui)));
    result.unwrap()
}

#[test]
fn fonts____monospace____has_one_width_for_all_characters() {
    let (mono, usual) = with_fonts(|ui| {
        let widths = |font: FontId| {
            let width = |c| ui.fonts_mut(|fonts| fonts.glyph_width(&font, c));
            ['i', 'W', '.', '0', 'é', 'Ω', 'Ж', '─', '│', '→'].map(width)
        };
        (
            widths(FontId::monospace(14.0)),
            widths(FontId::proportional(14.0)),
        )
    });

    assert!(mono.iter().all(|width| *width == mono[0]), "{mono:?}");
    assert!(usual[0] < usual[1], "{usual:?}");
}

// In egui 0.35, `has_glyph` denies all characters of the font that has the one for missing characters.
#[cfg(feature = "egui-038")]
#[test]
fn fonts____text_of_both_kinds____has_arrows_and_lines_of_boxes() {
    let missing = with_fonts(|ui| {
        let fonts = [FontId::monospace(14.0), FontId::proportional(14.0)];
        fonts.map(|font| {
            let has = |c| ui.fonts_mut(|fonts| fonts.has_glyph(&font, c));
            let chars = "Aa09 héß Ω Ж … – € ←↑→↓ ├──└│┌┐█ ≤≥≠ ✓✗".chars();
            chars.filter(|c| !has(*c)).collect::<String>()
        })
    });

    assert_eq!(missing, ["", ""]);
}

#[test]
fn run____image_of_a_canvas____is_marked_as_one() {
    let mut panel = PanelContext::new();

    let frame = panel.run(input(vec![]), |ui| {
        ui.image((TextureId::User(5), vec2(10.0, 10.0)));
    });

    let mut ids = frame
        .primitives
        .iter()
        .map(|primitive| primitive.texture_id);
    assert!(ids.any(|id| id == 5 | CANVAS_BIT));
}

#[test]
fn run____same_input_again____goes_idle() {
    let mut panel = PanelContext::new();
    let mut held = input(vec![]);
    // Held modifiers must not count as a new event in each frame.
    held.modifiers = modifier::SHIFT;

    for _ in 0..5 {
        panel.run(held.clone(), label);
    }
    let frame = panel.run(held, label);

    assert_eq!(frame.repaint_after_ms, None);
    assert!(frame.textures_set.is_empty());
    assert_eq!(frame.cursor, cursor::DEFAULT);
}

#[test]
fn run____any_key_name____arrives_as_the_same_key() {
    let mut panel = PanelContext::new();

    for key in Key::ALL {
        let event = UiEvent::Key {
            key: key.name().into(),
            pressed: true,
            repeat: false,
            modifiers: 0,
        };
        let mut pressed = false;
        panel.run(input(vec![event]), |ui| {
            pressed |= ui.input(|input| input.key_pressed(*key));
        });

        assert!(pressed, "{key:?}");
    }
}

#[test]
fn run____two_fingers____zoom_and_turn() {
    let mut panel = PanelContext::new();
    let finger = |id, phase, pos| UiEvent::Touch {
        device: 1,
        id,
        phase,
        pos,
        force: None,
    };
    let down = vec![
        // The first finger is the pointer too. Without one, egui sees no gesture.
        UiEvent::PointerMoved([100.0, 100.0]),
        finger(1, touch_phase::START, [100.0, 100.0]),
        finger(2, touch_phase::START, [150.0, 100.0]),
    ];
    // Twice as far apart, and a quarter of a turn.
    let moved = vec![finger(2, touch_phase::MOVE, [100.0, 200.0])];

    panel.run(input(down), label);
    // egui goes by where the pointer was before.
    panel.run(input(vec![]), label);
    let mut seen = None;
    panel.run(input(moved), |ui| {
        seen = ui.input(|input| Some((input.zoom_delta(), input.multi_touch()?.rotation_delta)));
    });

    let (zoom, turned) = seen.unwrap();
    assert!((zoom - 2.0).abs() < 0.001, "{zoom}");
    assert!((turned - TAU / 4.0).abs() < 0.001, "{turned}");
}

#[test]
fn run____gestures_of_a_touchpad____zoom_and_turn() {
    let mut panel = PanelContext::new();

    let mut seen = None;
    panel.run(
        input(vec![UiEvent::Zoom(2.0), UiEvent::Rotate(0.5)]),
        |ui| {
            seen = Some(ui.input(|input| (input.zoom_delta(), input.rotation_delta())));
        },
    );

    assert_eq!(seen, Some((2.0, 0.5)));
}

#[test]
fn run____unknown_button_and_key____are_ignored() {
    let mut panel = PanelContext::new();
    let events = vec![
        UiEvent::PointerButton {
            pos: [1.0, 1.0],
            button: 200,
            pressed: true,
            modifiers: 0,
        },
        UiEvent::Key {
            key: "NoSuchKey".into(),
            pressed: true,
            repeat: false,
            modifiers: 0,
        },
        UiEvent::Touch {
            device: 1,
            id: 1,
            phase: 200,
            pos: [1.0, 1.0],
            force: None,
        },
    ];

    let mut received = usize::MAX;
    // The focus has to settle first, since it is an event too.
    panel.run(input(vec![]), label);
    panel.run(input(events), |ui| {
        received = ui.input(|input| input.events.len());
    });

    assert_eq!(received, 0);
}

/// Selects the text of a field, presses the secondary button at a place, and returns the text that is copied then.
fn copied_after_press(pos: [f32; 2]) -> Option<String> {
    let mut panel = PanelContext::new();
    let mut text = "Hello".to_owned();
    let mut frame = |events| {
        panel.run(input(events), |ui| {
            let place = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 40.0));
            let field = ui.put(place, TextEdit::multiline(&mut text));
            field.request_focus();
        })
    };
    let press = |button, pressed| UiEvent::PointerButton {
        pos,
        button,
        pressed,
        modifiers: 0,
    };
    let select_all = UiEvent::Key {
        key: "A".to_owned(),
        pressed: true,
        repeat: false,
        modifiers: modifier::COMMAND,
    };
    frame(vec![]);
    frame(vec![select_all]);
    frame(vec![UiEvent::PointerMoved(pos)]);
    frame(vec![press(button::SECONDARY, true)]);
    frame(vec![press(button::SECONDARY, false)]);
    let copied = copied_text(&frame(vec![UiEvent::Copy]));
    frame(vec![press(button::PRIMARY, true)]);
    frame(vec![press(button::PRIMARY, false)]);
    let after = copied_text(&frame(vec![UiEvent::Copy]));
    assert_ne!(after.as_deref(), Some("Hello"));
    copied
}

fn copied_text(frame: &FrameOut) -> Option<String> {
    frame.outputs.iter().find_map(|output| match output {
        UiOutput::CopyText(text) => Some(text.clone()),
        UiOutput::OpenUrl(_) => None,
    })
}

#[test]
fn run____secondary_button_on_selected_text____keeps_the_selection() {
    let copied = copied_after_press([20.0, 10.0]);

    assert_eq!(copied.as_deref(), Some("Hello"));
}
