use std::sync::Arc;

use pw_abi::{FrameIn, FrameOut, UiOutput};

use crate::egui::{Context, FontData, FontDefinitions, FontFamily, FullOutput, Ui};
use crate::input::{InputState, keep_selection};
use crate::{output, taken_keys};

const ROBOTO: &str = "Roboto";
const MONO: &str = "JetBrains Mono";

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
        let output = self.draw(input, draw);
        self.convert(output)
    }

    /// The first half of [`PanelContext::run`]. Tests look at the result.
    pub(crate) fn draw(&mut self, input: FrameIn, draw: impl FnMut(&mut Ui)) -> FullOutput {
        // Whatever a module has asked for outside of a frame.
        taken_keys::take();
        let mut raw_input = self.input.raw_input(input);
        keep_selection(&self.ctx, &mut raw_input.events);
        self.ctx.run_ui(raw_input, draw)
    }

    /// The second half. egui's textures get out of step without it.
    pub(crate) fn convert(&self, output: FullOutput) -> FrameOut {
        let mut frame = output::convert(&self.ctx, output);
        let keys = taken_keys::take();
        if !keys.is_empty() {
            frame.outputs.push(UiOutput::TakeKeys(keys));
        }
        frame
    }

    /// Has egui describe its widgets, as for a screen reader.
    #[cfg(feature = "testing")]
    pub(crate) fn describe_widgets(&self) {
        self.ctx.enable_accesskit();
    }
}

/// The same fonts as those of the shell. Each fills in the characters that the other one lacks.
pub(crate) fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    for (name, bytes) in [
        (ROBOTO, pw_fonts::ROBOTO_REGULAR),
        (MONO, pw_fonts::JETBRAINS_MONO_REGULAR),
    ] {
        let font = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.to_owned(), font);
    }
    for (family, names) in [
        (FontFamily::Proportional, [ROBOTO, MONO]),
        (FontFamily::Monospace, [MONO, ROBOTO]),
    ] {
        let names = names.map(str::to_owned).to_vec();
        fonts.families.insert(family, names);
    }
    fonts
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
