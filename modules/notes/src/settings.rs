//! What the user can set for all notes, and the page for it.

use modshell_sdk::egui::{FontId, Slider, Ui};
use serde::{Deserialize, Serialize};

/// Smallest and largest size of the text, in points.
const TEXT_SIZE: (u8, u8) = (8, 40);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    /// Size of the text in the editors, in points.
    text_size: u8,
}

impl Default for Settings {
    fn default() -> Self {
        // The size of egui's other texts.
        Self { text_size: 13 }
    }
}

impl Settings {
    /// Without values that the page does not allow either.
    pub(crate) fn checked(self) -> Self {
        let (min, max) = TEXT_SIZE;
        Self {
            text_size: self.text_size.clamp(min, max),
        }
    }

    /// The font for notes.
    pub(crate) fn font(&self) -> FontId {
        FontId::proportional(self.text_size.into())
    }

    /// The settings page. A change counts at once: the panels are drawn again after it.
    pub(crate) fn page(&mut self, ui: &mut Ui) {
        ui.label("Size of the text in notes");
        let (min, max) = TEXT_SIZE;
        ui.add(Slider::new(&mut self.text_size, min..=max));
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
