//! What is specific to egui 0.38.

use egui_038::{
    Event, IMEPurpose, ImageData, Modifiers, MouseWheelSource, MouseWheelUnit, RawInput, TextureId,
    TexturesDelta, TouchPhase, Vec2, epaint::ImageDelta, output::IMEOutput,
};
use pw_abi::{ime_purpose, scroll_source};

/// Tells egui which modifier keys are held. This version has an event for them. Any event makes egui
/// draw another frame, so it must not be sent every time.
pub(crate) fn set_modifiers(raw_input: &mut RawInput, modifiers: Modifiers, changed: bool) {
    if changed {
        raw_input.events.push(Event::ModifiersChanged(modifiers));
    }
}

pub(crate) fn mouse_wheel(
    unit: MouseWheelUnit,
    delta: Vec2,
    phase: TouchPhase,
    source: u8,
    modifiers: Modifiers,
) -> Event {
    Event::MouseWheel {
        unit,
        delta,
        phase,
        source: match source {
            scroll_source::WHEEL => MouseWheelSource::Wheel,
            scroll_source::TRACKPAD => MouseWheelSource::Trackpad,
            scroll_source::MOMENTUM => MouseWheelSource::Momentum,
            _ => MouseWheelSource::Unknown,
        },
        modifiers,
    }
}

/// What an input method is for, as a value from [`ime_purpose`].
pub(crate) fn ime_purpose(ime: &IMEOutput) -> u8 {
    match ime.purpose {
        IMEPurpose::Normal => ime_purpose::NORMAL,
        IMEPurpose::Password => ime_purpose::PASSWORD,
        IMEPurpose::Terminal => ime_purpose::TERMINAL,
    }
}

/// Takes out the patches, in order for each texture, and the textures to free.
pub(crate) fn take_textures(
    mut delta: TexturesDelta,
) -> (Vec<(TextureId, ImageDelta)>, Vec<TextureId>) {
    let set = delta
        .set
        .drain()
        .flat_map(|(id, patches)| patches.into_iter().map(move |patch| (id, patch)))
        .collect();
    (set, delta.free.drain().collect())
}

/// Size in pixels, and premultiplied RGBA.
pub(crate) fn pixels(image: &ImageData) -> ([usize; 2], Vec<u8>) {
    let ImageData::Color(image) = image;
    let pixels = image.pixels().iter();
    let rgba = pixels.flat_map(|pixel| pixel.to_array()).collect();
    (image.resolution(), rgba)
}
