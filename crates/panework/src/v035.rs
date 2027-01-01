//! What is specific to egui 0.35.

use egui_035::{
    ColorImage, Event, ImageData, Modifiers, MouseWheelUnit, RawInput, TextureId, TexturesDelta,
    TouchPhase, Vec2, epaint::ImageDelta,
};
#[cfg(feature = "markdown-035")]
pub(crate) use egui_commonmark_035 as egui_commonmark;

/// Tells egui which modifier keys are held. This version has a field for them.
pub(crate) fn set_modifiers(raw_input: &mut RawInput, modifiers: Modifiers, _changed: bool) {
    raw_input.modifiers = modifiers;
}

pub(crate) fn mouse_wheel(unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        unit,
        delta,
        phase: TouchPhase::Move,
        modifiers,
    }
}

/// Takes out the patches, in order, and the textures to free.
pub(crate) fn take_textures(
    mut delta: TexturesDelta,
) -> (Vec<(TextureId, ImageDelta)>, Vec<TextureId>) {
    (
        std::mem::take(&mut delta.set),
        std::mem::take(&mut delta.free),
    )
}

/// Size in pixels, and premultiplied RGBA.
pub(crate) fn pixels(image: &ImageData) -> ([usize; 2], Vec<u8>) {
    let ImageData::Color(image) = image;
    let ColorImage { size, pixels, .. } = image.as_ref();
    let rgba = pixels.iter().flat_map(|pixel| pixel.to_array()).collect();
    (*size, rgba)
}
