#![allow(non_snake_case)]

use egui::{Key, pos2};

use super::*;

fn view(hovered: bool, focused: bool) -> PanelView {
    PanelView {
        origin: pos2(100.0, 50.0),
        hovered,
        focused,
        button_down: true,
    }
}

fn button(pressed: bool) -> Event {
    Event::PointerButton {
        pos: pos2(110.0, 70.0),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::SHIFT,
    }
}

#[test]
fn collect____press_in_panel____is_relative_and_takes_focus() {
    let mut tracker = InputTracker::default();

    let input = tracker.collect(&[button(true)], view(true, false));

    assert!(input.pressed);
    assert_eq!(
        input.events,
        [UiEvent::PointerButton {
            pos: [10.0, 20.0],
            button: button::PRIMARY,
            pressed: true,
            modifiers: modifier::SHIFT,
        }]
    );
}

#[test]
fn collect____drag_out_of_panel____continues_until_release() {
    let mut tracker = InputTracker::default();
    tracker.collect(&[button(true)], view(true, false));

    let moved = tracker.collect(&[Event::PointerMoved(pos2(0.0, 0.0))], view(false, true));
    let released = tracker.collect(&[button(false)], view(false, true));

    assert_eq!(moved.events, [UiEvent::PointerMoved([-100.0, -50.0])]);
    assert!(matches!(
        released.events[..],
        [
            UiEvent::PointerButton { pressed: false, .. },
            UiEvent::PointerGone
        ]
    ));
}

#[test]
fn collect____release_was_missed____is_made_up_outside() {
    let mut tracker = InputTracker::default();
    tracker.collect(&[button(true)], view(true, false));
    let after = PanelView {
        button_down: false,
        ..view(false, false)
    };

    let input = tracker.collect(&[], after);
    let next = tracker.collect(&[], after);

    assert!(matches!(
        input.events[..],
        [
            UiEvent::PointerMoved(_),
            UiEvent::PointerButton {
                pos: NOWHERE,
                button: button::PRIMARY,
                pressed: false,
                ..
            },
            UiEvent::PointerGone
        ]
    ));
    assert_eq!(next.events, []);
}

#[test]
fn collect____press_elsewhere____is_not_sent() {
    let mut tracker = InputTracker::default();

    let pressed = tracker.collect(&[button(true)], view(false, false));
    // Released over the panel, after dragging something in from outside.
    let released = tracker.collect(&[button(false)], view(true, false));

    assert!(!pressed.pressed);
    assert_eq!(pressed.events, []);
    assert_eq!(released.events, []);
}

#[test]
fn collect____pointer_leaves____is_told_once() {
    let mut tracker = InputTracker::default();
    tracker.collect(&[Event::PointerMoved(pos2(120.0, 60.0))], view(true, false));

    let leaves = tracker.collect(&[Event::PointerMoved(pos2(0.0, 0.0))], view(false, false));
    let after = tracker.collect(&[Event::PointerMoved(pos2(1.0, 0.0))], view(false, false));

    assert_eq!(leaves.events, [UiEvent::PointerGone]);
    assert_eq!(after.events, []);
}

#[test]
fn collect____keys____only_go_to_focused_panel() {
    let mut tracker = InputTracker::default();
    let events = [
        Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text("é".into()),
    ];

    let unfocused = tracker.collect(&events, view(true, false));
    let focused = tracker.collect(&events, view(true, true));

    assert_eq!(unfocused.events, []);
    assert_eq!(
        focused.events,
        [
            UiEvent::Key {
                key: "Tab".into(),
                pressed: true,
                repeat: false,
                modifiers: 0,
            },
            UiEvent::Text("é".into())
        ]
    );
}
