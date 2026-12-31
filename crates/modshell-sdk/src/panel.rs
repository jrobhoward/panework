use std::sync::Arc;

use modshell_abi::{FrameIn, FrameOut};

use crate::egui::{Context, FontData, FontDefinitions, FontFamily, Ui};
use crate::input::InputState;
use crate::output;

/// One panel's egui state.
pub(crate) struct PanelContext {
    ctx: Context,
    input: InputState,
}

impl PanelContext {
    pub(crate) fn new() -> Self {
        let ctx = Context::default();
        ctx.set_fonts(fonts());
        // The shell owns the zoom level. It reaches the module as `pixels_per_point`.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        Self {
            ctx,
            input: InputState::default(),
        }
    }

    /// Draws one frame. egui may call `draw` more than once.
    pub(crate) fn run(&mut self, input: FrameIn, draw: impl FnMut(&mut Ui)) -> FrameOut {
        let raw_input = self.input.raw_input(input);
        let output = self.ctx.run_ui(raw_input, draw);
        output::convert(&self.ctx, output)
    }
}

pub(crate) fn fonts() -> FontDefinitions {
    let name = "Roboto";
    let mut fonts = FontDefinitions::empty();
    let roboto = FontData::from_static(modshell_fonts::ROBOTO_REGULAR);
    fonts.font_data.insert(name.to_owned(), Arc::new(roboto));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    fonts
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
