use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

const ROBOTO: &str = "Roboto";
const MONO: &str = "JetBrains Mono";

/// The shell's fonts. Each fills in the characters that the other one lacks. The SDK gives modules the same.
pub(crate) fn definitions() -> FontDefinitions {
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
