#![allow(non_snake_case)]

use egui::{Key, Rect, pos2, vec2};

use super::*;

fn view(hovered: bool, focused: bool) -> PanelView {
    PanelView {
        origin: pos2(100.0, 50.0),
        hovered,
        focused,
        button_down: true,
        touched: true,
    }
}

/// A panel between (100, 50) and (200, 150), with nothing above it.
fn collect(tracker: &mut InputTracker, events: &[Event], view: PanelView) -> PanelInput {
    let panel = Rect::from_min_max(pos2(100.0, 50.0), pos2(200.0, 150.0));
    tracker.collect(events, view, |pos| panel.contains(pos))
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

    let input = collect(&mut tracker, &[button(true)], view(true, false));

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
    collect(&mut tracker, &[button(true)], view(true, false));

    let moved = collect(
        &mut tracker,
        &[Event::PointerMoved(pos2(0.0, 0.0))],
        view(false, true),
    );
    let released = collect(&mut tracker, &[button(false)], view(false, true));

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
    collect(&mut tracker, &[button(true)], view(true, false));
    let after = PanelView {
        button_down: false,
        ..view(false, false)
    };

    let input = collect(&mut tracker, &[], after);
    let next = collect(&mut tracker, &[], after);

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

    let pressed = collect(&mut tracker, &[button(true)], view(false, false));
    // Released over the panel, after dragging something in from outside.
    let released = collect(&mut tracker, &[button(false)], view(true, false));

    assert!(!pressed.pressed);
    assert_eq!(pressed.events, []);
    assert_eq!(released.events, []);
}

#[test]
fn collect____pointer_leaves____is_told_once() {
    let mut tracker = InputTracker::default();
    collect(
        &mut tracker,
        &[Event::PointerMoved(pos2(120.0, 60.0))],
        view(true, false),
    );

    let leaves = collect(
        &mut tracker,
        &[Event::PointerMoved(pos2(0.0, 0.0))],
        view(false, false),
    );
    let after = collect(
        &mut tracker,
        &[Event::PointerMoved(pos2(1.0, 0.0))],
        view(false, false),
    );

    assert_eq!(leaves.events, [UiEvent::PointerGone]);
    assert_eq!(after.events, []);
}

#[test]
fn collect____keys____only_go_to_focused_panel() {
    let mut tracker = InputTracker::default();
    let events = [
        Event::Key {
            key: Key::Z,
            physical_key: Some(Key::Y),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text("é".into()),
        Event::Ime(ImeEvent::Preedit {
            text: "にほん".into(),
            active_range_chars: Some(1..3),
        }),
    ];

    let unfocused = collect(&mut tracker, &events, view(true, false));
    let focused = collect(&mut tracker, &events, view(true, true));

    assert_eq!(unfocused.events, []);
    assert_eq!(
        focused.events,
        [
            UiEvent::Key {
                key: "Z".into(),
                pressed: true,
                repeat: false,
                modifiers: 0,
                physical: Some("Y".into()),
            },
            UiEvent::Text("é".into()),
            UiEvent::ImePreedit {
                text: "にほん".into(),
                active: Some([1, 3]),
            },
        ]
    );
}

fn touch(id: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch {
        device_id: TouchDeviceId(7),
        id: TouchId(id),
        phase,
        pos,
        force: Some(0.5),
    }
}

fn touched(id: u64, phase: u8, pos: [f32; 2]) -> UiEvent {
    UiEvent::Touch {
        device: 7,
        id,
        phase,
        pos,
        force: Some(0.5),
    }
}

#[test]
fn collect____finger_put_down_in_panel____belongs_to_it_until_it_is_lifted() {
    let mut tracker = InputTracker::default();
    let (inside, outside) = (pos2(110.0, 70.0), pos2(0.0, 0.0));

    // The pointer is with the first finger, which is elsewhere.
    let down = collect(
        &mut tracker,
        &[touch(2, TouchPhase::Start, inside)],
        view(false, false),
    );
    let after = [
        touch(2, TouchPhase::Move, outside),
        touch(2, TouchPhase::End, outside),
        touch(2, TouchPhase::Move, inside),
    ];
    let after = collect(&mut tracker, &after, view(false, false));

    assert_eq!(down.events, [touched(2, touch_phase::START, [10.0, 20.0])]);
    assert_eq!(
        after.events,
        [
            touched(2, touch_phase::MOVE, [-100.0, -50.0]),
            touched(2, touch_phase::END, [-100.0, -50.0]),
        ]
    );
}

#[test]
fn collect____finger_put_down_elsewhere____is_not_sent() {
    let mut tracker = InputTracker::default();
    let (inside, outside) = (pos2(110.0, 70.0), pos2(0.0, 0.0));

    let events = [
        touch(1, TouchPhase::Start, outside),
        touch(1, TouchPhase::Move, inside),
        touch(1, TouchPhase::End, inside),
        touch(2, TouchPhase::Cancel, inside),
    ];
    let input = collect(&mut tracker, &events, view(true, true));

    assert_eq!(input.events, []);
}

/// It was hidden meanwhile.
#[test]
fn collect____lifting_was_missed____is_cancelled_once() {
    let mut tracker = InputTracker::default();
    let start = touch(1, TouchPhase::Start, pos2(110.0, 70.0));
    collect(&mut tracker, &[start], view(false, false));
    let after = PanelView {
        touched: false,
        ..view(false, false)
    };

    let input = collect(&mut tracker, &[], after);
    let next = collect(&mut tracker, &[], after);

    let cancelled = UiEvent::Touch {
        device: 7,
        id: 1,
        phase: touch_phase::CANCEL,
        pos: NOWHERE,
        force: None,
    };
    assert_eq!(input.events, [cancelled]);
    assert_eq!(next.events, []);
}

#[test]
fn collect____gestures_of_a_touchpad____go_to_the_panel_under_the_pointer() {
    let mut tracker = InputTracker::default();
    let events = [Event::Zoom(1.5), Event::Rotate(0.5)];

    let elsewhere = collect(&mut tracker, &events, view(false, true));
    let here = collect(&mut tracker, &events, view(true, false));

    assert_eq!(elsewhere.events, []);
    assert_eq!(here.events, [UiEvent::Zoom(1.5), UiEvent::Rotate(0.5)]);
}

#[test]
fn collect____fingers_on_a_touchpad____tells_when_they_begin_and_end() {
    let mut tracker = InputTracker::default();
    let scroll = |phase, source| Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(1.0, 2.0),
        phase,
        source,
        modifiers: Modifiers::SHIFT,
    };
    let scrolled = |phase, source| UiEvent::Scroll {
        delta: [1.0, 2.0],
        unit: scroll_unit::POINT,
        modifiers: modifier::SHIFT,
        phase,
        source,
    };

    let events = [
        scroll(TouchPhase::Start, MouseWheelSource::Trackpad),
        scroll(TouchPhase::End, MouseWheelSource::Trackpad),
        scroll(TouchPhase::Move, MouseWheelSource::Momentum),
        scroll(TouchPhase::Move, MouseWheelSource::Wheel),
    ];
    let input = collect(&mut tracker, &events, view(true, false));

    assert_eq!(
        input.events,
        [
            scrolled(touch_phase::START, scroll_source::TRACKPAD),
            scrolled(touch_phase::END, scroll_source::TRACKPAD),
            scrolled(touch_phase::MOVE, scroll_source::MOMENTUM),
            scrolled(touch_phase::MOVE, scroll_source::WHEEL),
        ]
    );
}
