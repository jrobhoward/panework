//! What the user can set for all texts, and the page for it.

use panework::egui::{FontId, Slider, Ui};
use serde::{Deserialize, Serialize};

use crate::text::Indent;

/// Smallest and largest size of the text, in points.
const TEXT_SIZE: (u8, u8) = (8, 40);
/// Fewest and most columns of a tab.
const TAB_WIDTH: (u8, u8) = (1, 16);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    /// Size of the text, in points.
    text_size: u8,
    /// Columns of a tab, and of one level of indentation.
    tab_width: u8,
    has_vim_keys: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            text_size: 13,
            tab_width: 4,
            has_vim_keys: false,
        }
    }
}

impl Settings {
    /// Without values that the page does not allow either.
    pub(crate) fn checked(self) -> Self {
        Self {
            text_size: self.text_size.clamp(TEXT_SIZE.0, TEXT_SIZE.1),
            tab_width: self.tab_width.clamp(TAB_WIDTH.0, TAB_WIDTH.1),
            ..self
        }
    }

    pub(crate) fn font(&self) -> FontId {
        FontId::monospace(self.text_size.into())
    }

    /// What a tab is in a text that does not show it.
    pub(crate) fn indent(&self) -> Indent {
        Indent {
            width: self.tab_width.into(),
            with_tabs: false,
        }
    }

    pub(crate) fn has_vim_keys(&self) -> bool {
        self.has_vim_keys
    }

    /// The page in the options. A change counts at once: the panels are drawn again after it.
    pub(crate) fn page(&mut self, ui: &mut Ui) {
        let label = ui.label("Size of the text").id;
        let (min, max) = TEXT_SIZE;
        ui.add(Slider::new(&mut self.text_size, min..=max))
            .labelled_by(label);
        let label = ui.label("Columns of a tab").id;
        let (min, max) = TAB_WIDTH;
        ui.add(Slider::new(&mut self.tab_width, min..=max))
            .labelled_by(label)
            .on_hover_text("Also how far a line is indented with the key Tab.");
        ui.checkbox(&mut self.has_vim_keys, "Keys of Vim")
            .on_hover_text("Help/Documentation says which ones there are.");
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
