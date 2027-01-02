use egui::{
    Event, ImeEvent, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2,
    TouchDeviceId, TouchId, TouchPhase,
};
use pw_abi::{UiEvent, button, modifier, scroll_source, scroll_unit, touch_phase};

/// How the shell sees a panel in the current frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanelView {
    /// The panel's top-left corner in the window.
    pub(crate) origin: Pos2,
    /// Whether the pointer is over the panel, with nothing in between.
    pub(crate) hovered: bool,
    /// Whether the panel has the keyboard focus.
    pub(crate) focused: bool,
    /// Whether any pointer button is still down after this frame's events.
    pub(crate) button_down: bool,
    /// Whether any finger is still down after this frame's events.
    pub(crate) touched: bool,
}

/// A place in no panel, so that letting go of a button there clicks nothing.
const NOWHERE: [f32; 2] = [-1.0e6, -1.0e6];

/// Picks the events that belong to a panel, and remembers what it was told about the pointer.
#[derive(Debug, Default)]
pub(crate) struct InputTracker {
    /// Whether the panel thinks the pointer is over it.
    inside: bool,
    /// Buttons that were pressed in the panel and are still down, as bits. While there are any, the
    /// panel gets pointer events from outside too, so that dragging works.
    buttons: u8,
    /// Fingers that were put down in the panel and are still there. It gets their events from outside too.
    touches: Vec<(TouchDeviceId, TouchId)>,
}

#[derive(Debug, Default)]
pub(crate) struct PanelInput {
    pub(crate) events: Vec<UiEvent>,
    /// Whether a button was pressed in the panel, which gives it the focus.
    pub(crate) pressed: bool,
}

impl InputTracker {
    /// Whether there is a finger that was put down in the panel.
    pub(crate) fn is_touched(&self) -> bool {
        !self.touches.is_empty()
    }

    /// `is_here` says whether a place in the window is in the panel, with nothing in between. Only the pointer has
    /// [`PanelView::hovered`], and the other fingers are elsewhere.
    pub(crate) fn collect(
        &mut self,
        events: &[Event],
        view: PanelView,
        is_here: impl Fn(Pos2) -> bool,
    ) -> PanelInput {
        let mut input = PanelInput::default();
        for event in events {
            let event = match event {
                Event::PointerMoved(_)
                | Event::PointerButton { .. }
                | Event::PointerGone
                | Event::MouseWheel { .. }
                | Event::Zoom(_)
                | Event::Rotate(_) => self.pointer_event(event, view),
                Event::Touch { .. } => self.touch_event(event, view.origin, &is_here),
                _ if view.focused || input.pressed => keyboard_event(event),
                _ => None,
            };
            if let Some(UiEvent::PointerButton { pressed: true, .. }) = event {
                input.pressed = true;
            }
            input.events.extend(event);
        }
        // A panel that was hidden for a while can have missed the release.
        if !view.button_down && self.buttons != 0 {
            input.events.push(UiEvent::PointerMoved(NOWHERE));
            for button in button::PRIMARY..=button::EXTRA2 {
                if self.buttons & (1 << button) != 0 {
                    input.events.push(UiEvent::PointerButton {
                        pos: NOWHERE,
                        button,
                        pressed: false,
                        modifiers: 0,
                    });
                }
            }
            self.buttons = 0;
        }
        if !view.touched {
            for (device, id) in self.touches.drain(..) {
                input.events.push(UiEvent::Touch {
                    device: device.0,
                    id: id.0,
                    phase: touch_phase::CANCEL,
                    pos: NOWHERE,
                    force: None,
                });
            }
        }
        // Something can also cover the panel while the pointer stays where it is.
        if self.inside && !view.hovered && self.buttons == 0 {
            self.inside = false;
            input.events.push(UiEvent::PointerGone);
        }
        input
    }

    fn pointer_event(&mut self, event: &Event, view: PanelView) -> Option<UiEvent> {
        let local = |pos: Pos2| (pos - view.origin).into();
        match event {
            Event::PointerMoved(pos) if view.hovered || self.buttons != 0 => {
                self.inside = true;
                Some(UiEvent::PointerMoved(local(*pos)))
            }
            Event::PointerGone if self.inside => {
                self.inside = false;
                Some(UiEvent::PointerGone)
            }
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: held,
            } => {
                let button = button_code(*button);
                let bit = 1 << button;
                if *pressed {
                    if !view.hovered {
                        return None;
                    }
                    self.inside = true;
                    self.buttons |= bit;
                } else {
                    if self.buttons & bit == 0 {
                        return None;
                    }
                    self.buttons &= !bit;
                }
                Some(UiEvent::PointerButton {
                    pos: local(*pos),
                    button,
                    pressed: *pressed,
                    modifiers: modifier_bits(*held),
                })
            }
            Event::MouseWheel {
                unit,
                delta,
                phase,
                source,
                modifiers: held,
            } if view.hovered => Some(UiEvent::Scroll {
                delta: (*delta).into(),
                unit: match unit {
                    MouseWheelUnit::Point => scroll_unit::POINT,
                    MouseWheelUnit::Line => scroll_unit::LINE,
                    MouseWheelUnit::Page => scroll_unit::PAGE,
                },
                modifiers: modifier_bits(*held),
                phase: phase_code(*phase),
                source: match source {
                    MouseWheelSource::Unknown => scroll_source::UNKNOWN,
                    MouseWheelSource::Wheel => scroll_source::WHEEL,
                    MouseWheelSource::Trackpad => scroll_source::TRACKPAD,
                    MouseWheelSource::Momentum => scroll_source::MOMENTUM,
                },
            }),
            Event::Zoom(factor) if view.hovered => Some(UiEvent::Zoom(*factor)),
            Event::Rotate(radians) if view.hovered => Some(UiEvent::Rotate(*radians)),
            _ => None,
        }
    }

    /// A finger belongs to the panel in which it was put down, until it is lifted.
    fn touch_event(
        &mut self,
        event: &Event,
        origin: Pos2,
        is_here: impl Fn(Pos2) -> bool,
    ) -> Option<UiEvent> {
        let Event::Touch {
            device_id,
            id,
            phase,
            pos,
            force,
        } = event
        else {
            return None;
        };
        let finger = (*device_id, *id);
        let known = self.touches.iter().position(|other| *other == finger);
        match (phase, known) {
            (TouchPhase::Start, None) if is_here(*pos) => self.touches.push(finger),
            (TouchPhase::Move, Some(_)) => {}
            (TouchPhase::End | TouchPhase::Cancel, Some(index)) => {
                self.touches.remove(index);
            }
            _ => return None,
        }
        Some(UiEvent::Touch {
            device: device_id.0,
            id: id.0,
            phase: phase_code(*phase),
            pos: (*pos - origin).into(),
            force: *force,
        })
    }
}

/// Events for the panel with the focus.
fn keyboard_event(event: &Event) -> Option<UiEvent> {
    Some(match event {
        Event::Key {
            key,
            physical_key,
            pressed,
            repeat,
            modifiers: held,
        } => UiEvent::Key {
            key: key.name().to_owned(),
            pressed: *pressed,
            repeat: *repeat,
            modifiers: modifier_bits(*held),
            physical: physical_key.map(|key| key.name().to_owned()),
        },
        Event::Text(text) => UiEvent::Text(text.clone()),
        Event::Copy => UiEvent::Copy,
        Event::Cut => UiEvent::Cut,
        Event::Paste(text) => UiEvent::Paste(text.clone()),
        Event::Ime(ImeEvent::Preedit {
            text,
            active_range_chars,
        }) => UiEvent::ImePreedit {
            text: text.clone(),
            active: active_range_chars.as_ref().and_then(|active| {
                let [start, end] = [active.start, active.end].map(u32::try_from);
                Some([start.ok()?, end.ok()?])
            }),
        },
        Event::Ime(ImeEvent::Commit(text)) => UiEvent::ImeCommit(text.clone()),
        _ => return None,
    })
}

pub(crate) fn modifier_bits(modifiers: Modifiers) -> u8 {
    [
        (modifiers.alt, modifier::ALT),
        (modifiers.ctrl, modifier::CTRL),
        (modifiers.shift, modifier::SHIFT),
        (modifiers.mac_cmd, modifier::MAC_CMD),
        (modifiers.command, modifier::COMMAND),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(0, |bits, (_, bit)| bits | bit)
}

fn phase_code(phase: TouchPhase) -> u8 {
    match phase {
        TouchPhase::Start => touch_phase::START,
        TouchPhase::Move => touch_phase::MOVE,
        TouchPhase::End => touch_phase::END,
        TouchPhase::Cancel => touch_phase::CANCEL,
    }
}

fn button_code(button: PointerButton) -> u8 {
    match button {
        PointerButton::Primary => button::PRIMARY,
        PointerButton::Secondary => button::SECONDARY,
        PointerButton::Middle => button::MIDDLE,
        PointerButton::Extra1 => button::EXTRA1,
        PointerButton::Extra2 => button::EXTRA2,
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod input_tests;
