use egui::{Event, ImeEvent, Modifiers, MouseWheelUnit, PointerButton, Pos2};
use modshell_abi::{UiEvent, button, modifier, scroll_unit};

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
}

#[derive(Debug, Default)]
pub(crate) struct PanelInput {
    pub(crate) events: Vec<UiEvent>,
    /// Whether a button was pressed in the panel, which gives it the focus.
    pub(crate) pressed: bool,
}

impl InputTracker {
    pub(crate) fn collect(&mut self, events: &[Event], view: PanelView) -> PanelInput {
        let mut input = PanelInput::default();
        for event in events {
            let event = match event {
                Event::PointerMoved(_)
                | Event::PointerButton { .. }
                | Event::PointerGone
                | Event::MouseWheel { .. } => self.pointer_event(event, view),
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
                modifiers: held,
                ..
            } if view.hovered => Some(UiEvent::Scroll {
                delta: (*delta).into(),
                unit: match unit {
                    MouseWheelUnit::Point => scroll_unit::POINT,
                    MouseWheelUnit::Line => scroll_unit::LINE,
                    MouseWheelUnit::Page => scroll_unit::PAGE,
                },
                modifiers: modifier_bits(*held),
            }),
            _ => None,
        }
    }
}

/// Events for the panel with the focus.
fn keyboard_event(event: &Event) -> Option<UiEvent> {
    Some(match event {
        Event::Key {
            key,
            pressed,
            repeat,
            modifiers: held,
            ..
        } => UiEvent::Key {
            key: key.name().to_owned(),
            pressed: *pressed,
            repeat: *repeat,
            modifiers: modifier_bits(*held),
        },
        Event::Text(text) => UiEvent::Text(text.clone()),
        Event::Copy => UiEvent::Copy,
        Event::Cut => UiEvent::Cut,
        Event::Paste(text) => UiEvent::Paste(text.clone()),
        Event::Ime(ImeEvent::Preedit { text, .. }) => UiEvent::ImePreedit(text.clone()),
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
