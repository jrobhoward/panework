use std::ops::Range;

use pw_abi::{FrameIn, UiEvent, button, modifier, scroll_unit, touch_phase};

use crate::egui::{
    Context, Event, ImeEvent, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect,
    TextEdit, Theme, TouchDeviceId, TouchId, TouchPhase, ViewportId,
};
use crate::version;

/// What egui wants to hear about only when it changes.
#[derive(Debug, Default)]
pub(crate) struct InputState {
    focused: bool,
    modifiers: Modifiers,
}

impl InputState {
    pub(crate) fn raw_input(&mut self, input: FrameIn) -> RawInput {
        let mut raw_input = RawInput::default();
        // Any event makes egui draw another frame, so this must not be sent every time.
        if self.focused != input.focused {
            self.focused = input.focused;
            // Losing the focus makes egui forget the keys held down.
            raw_input.events.push(Event::WindowFocused(input.focused));
            if !input.focused {
                self.modifiers = Modifiers::default();
            }
        }
        let modifiers = modifiers(input.modifiers);
        version::set_modifiers(&mut raw_input, modifiers, self.modifiers != modifiers);
        self.modifiers = modifiers;
        let events = input.events.into_iter().filter_map(event);
        raw_input.events.extend(events);

        raw_input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, input.size.into()));
        raw_input.max_texture_side = usize::try_from(input.max_texture_side).ok();
        raw_input.time = Some(input.time);
        raw_input.focused = input.focused;
        raw_input.system_theme = Some(if input.dark_mode {
            Theme::Dark
        } else {
            Theme::Light
        });
        let viewport = raw_input.viewports.entry(ViewportId::ROOT).or_default();
        viewport.native_pixels_per_point = Some(input.pixels_per_point);
        raw_input
    }
}

/// Takes out presses of the secondary button in a text field where something is selected. egui would put the cursor there,
/// and forget the selection. But the user wants to copy it: the shell opens a menu for that.
pub(crate) fn keep_selection(ctx: &Context, events: &mut Vec<Event>) {
    let Some(id) = ctx.memory(|memory| memory.focused()) else {
        return;
    };
    let selected = TextEdit::load_state(ctx, id).and_then(|field| field.cursor.char_range());
    if selected.is_none_or(|range| range.is_empty()) {
        return;
    }
    let Some(field) = ctx.read_response(id) else {
        return;
    };
    events.retain(|event| {
        !matches!(
            event,
            Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, .. }
                if field.interact_rect.contains(*pos)
        )
    });
}

/// Returns `None` for values this version doesn't know.
fn event(event: UiEvent) -> Option<Event> {
    Some(match event {
        UiEvent::PointerMoved(pos) => Event::PointerMoved(pos.into()),
        UiEvent::PointerGone => Event::PointerGone,
        UiEvent::PointerButton {
            pos,
            button,
            pressed,
            modifiers: bits,
        } => Event::PointerButton {
            pos: pos.into(),
            button: pointer_button(button)?,
            pressed,
            modifiers: modifiers(bits),
        },
        UiEvent::Scroll {
            delta,
            unit,
            modifiers: bits,
            phase,
            source,
        } => version::mouse_wheel(
            wheel_unit(unit)?,
            delta.into(),
            touch_phase(phase)?,
            source,
            modifiers(bits),
        ),
        UiEvent::Key {
            key,
            pressed,
            repeat,
            modifiers: bits,
            physical,
        } => Event::Key {
            key: Key::from_name(&key)?,
            physical_key: physical.and_then(|key| Key::from_name(&key)),
            pressed,
            repeat,
            modifiers: modifiers(bits),
        },
        UiEvent::Text(text) => Event::Text(text),
        UiEvent::Copy => Event::Copy,
        UiEvent::Cut => Event::Cut,
        UiEvent::Paste(text) => Event::Paste(text),
        UiEvent::ImePreedit { text, active } => Event::Ime(ImeEvent::Preedit {
            active_range_chars: active.and_then(|active| range_in(&text, active)),
            text,
        }),
        UiEvent::ImeCommit(text) => Event::Ime(ImeEvent::Commit(text)),
        UiEvent::Touch {
            device,
            id,
            phase,
            pos,
            force,
        } => Event::Touch {
            device_id: TouchDeviceId(device),
            id: TouchId(id),
            phase: touch_phase(phase)?,
            pos: pos.into(),
            force,
        },
        UiEvent::Zoom(factor) => Event::Zoom(factor),
        UiEvent::Rotate(radians) => Event::Rotate(radians),
    })
}

/// The part of a text, in characters. `None` if it is not within the text, which egui would rely on.
fn range_in(text: &str, [start, end]: [u32; 2]) -> Option<Range<usize>> {
    let [start, end] = [start, end].map(usize::try_from);
    let range = start.ok()?..end.ok()?;
    (range.start <= range.end && range.end <= text.chars().count()).then_some(range)
}

fn modifiers(bits: u8) -> Modifiers {
    Modifiers {
        alt: bits & modifier::ALT != 0,
        ctrl: bits & modifier::CTRL != 0,
        shift: bits & modifier::SHIFT != 0,
        mac_cmd: bits & modifier::MAC_CMD != 0,
        command: bits & modifier::COMMAND != 0,
    }
}

fn pointer_button(value: u8) -> Option<PointerButton> {
    Some(match value {
        button::PRIMARY => PointerButton::Primary,
        button::SECONDARY => PointerButton::Secondary,
        button::MIDDLE => PointerButton::Middle,
        button::EXTRA1 => PointerButton::Extra1,
        button::EXTRA2 => PointerButton::Extra2,
        _ => return None,
    })
}

fn touch_phase(value: u8) -> Option<TouchPhase> {
    Some(match value {
        touch_phase::START => TouchPhase::Start,
        touch_phase::MOVE => TouchPhase::Move,
        touch_phase::END => TouchPhase::End,
        touch_phase::CANCEL => TouchPhase::Cancel,
        _ => return None,
    })
}

fn wheel_unit(value: u8) -> Option<MouseWheelUnit> {
    Some(match value {
        scroll_unit::POINT => MouseWheelUnit::Point,
        scroll_unit::LINE => MouseWheelUnit::Line,
        scroll_unit::PAGE => MouseWheelUnit::Page,
        _ => return None,
    })
}
