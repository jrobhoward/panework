use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

const ROBOTO: &str = "Roboto";

/// The shell's fonts.
///
/// Monospace text uses Roboto too, so its columns do not line up.
pub(crate) fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let roboto = FontData::from_static(modshell_fonts::ROBOTO_REGULAR);
    fonts.font_data.insert(ROBOTO.to_owned(), Arc::new(roboto));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![ROBOTO.to_owned()]);
    }
    fonts
}
