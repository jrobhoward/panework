#![allow(non_snake_case)]

use modshell_abi::{CANVAS_BIT, UiEvent, cursor, modifier};

use crate::egui::{CentralPanel, Key, TextureId, vec2};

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
    ];

    let mut received = usize::MAX;
    // The focus has to settle first, since it is an event too.
    panel.run(input(vec![]), label);
    panel.run(input(events), |ui| {
        received = ui.input(|input| input.events.len());
    });

    assert_eq!(received, 0);
}
