//! Where the pointer is while files are dragged to the window. winit 0.30 does not say.

use egui::{Context, Pos2, RawInput};

/// Asks the system for the place in the window. `None` if the pointer is elsewhere.
#[cfg(target_os = "macos")]
pub(crate) fn find(ctx: &Context, input: &RawInput) -> Option<Pos2> {
    use objc2_core_graphics::CGEvent;

    let event = CGEvent::new(None)?;
    let place = CGEvent::location(Some(&event));
    #[allow(
        clippy::cast_possible_truncation,
        reason = "no screen is so large that this matters"
    )]
    let place = egui::pos2(place.x as f32, place.y as f32);
    in_window(place, ctx.zoom_factor(), input.viewport().inner_rect?)
}

/// Not built for this system. Files then can't be dropped, which is better than in the wrong panel.
#[cfg(not(target_os = "macos"))]
pub(crate) fn find(_ctx: &Context, _input: &RawInput) -> Option<Pos2> {
    None
}

/// `place` is in points of the system, from the top-left corner of the main screen. `window` is measured
/// from there too, but in egui's points, which are larger if the user zooms in.
#[cfg(any(target_os = "macos", test))]
fn in_window(place: Pos2, zoom: f32, window: egui::Rect) -> Option<Pos2> {
    let place = place / zoom;
    window
        .contains(place)
        .then(|| (place - window.min).to_pos2())
}

#[cfg(test)]
#[path = "pointer_tests.rs"]
mod pointer_tests;
