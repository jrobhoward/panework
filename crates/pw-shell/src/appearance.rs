use egui::gui_zoom::{self, kb_shortcuts};
use egui::{Button, Context, KeyboardShortcut, ThemePreference, Ui};
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;
/// Smallest and largest size of the interface, in percent. egui has the same limits for its keys.
const SIZE: (f32, f32) = (20.0, 500.0);

/// How the shell looks, as the user wants it. egui knows this while the shell runs, so this is only what is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Appearance {
    version: u32,
    theme: Theme,
    /// Size of the interface, in percent.
    size: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    System,
    Light,
    Dark,
}

/// Another size of the interface. egui has the keys for it, so this is for menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Zoom {
    Larger,
    Smaller,
    Normal,
}

impl Zoom {
    pub(crate) const ALL: [Self; 3] = [Self::Larger, Self::Smaller, Self::Normal];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Larger => "Larger",
            Self::Smaller => "Smaller",
            Self::Normal => "Normal size",
        }
    }

    pub(crate) fn keys(self) -> KeyboardShortcut {
        match self {
            Self::Larger => kb_shortcuts::ZOOM_IN,
            Self::Smaller => kb_shortcuts::ZOOM_OUT,
            Self::Normal => kb_shortcuts::ZOOM_RESET,
        }
    }

    pub(crate) fn apply(self, ctx: &Context) {
        match self {
            Self::Larger => gui_zoom::zoom_in(ctx),
            Self::Smaller => gui_zoom::zoom_out(ctx),
            Self::Normal => ctx.set_zoom_factor(1.0),
        }
    }
}

impl Appearance {
    /// Whether this would change anything.
    pub(crate) fn can_zoom(self, zoom: Zoom) -> bool {
        let size = f32::from(self.size);
        let (min, max) = SIZE;
        match zoom {
            Zoom::Larger => size < max,
            Zoom::Smaller => size > min,
            Zoom::Normal => self.size != 100,
        }
    }

    /// What egui uses now. The user can change the size with keys too.
    pub(crate) fn of(ctx: &Context) -> Self {
        let theme = match ctx.options(|options| options.theme_preference) {
            ThemePreference::System => Theme::System,
            ThemePreference::Light => Theme::Light,
            ThemePreference::Dark => Theme::Dark,
        };
        Self {
            version: VERSION,
            theme,
            size: percent(ctx),
        }
    }

    pub(crate) fn apply(self, ctx: &Context) {
        ctx.set_theme(match self.theme {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        let (min, max) = SIZE;
        ctx.set_zoom_factor(f32::from(self.size).clamp(min, max) / 100.0);
    }

    pub(crate) fn encode(self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(&self).map_err(|error| error.to_string())
    }

    pub(crate) fn decode(json: &[u8]) -> Result<Self, String> {
        let appearance: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
        if appearance.version != VERSION {
            return Err(format!("it has the unknown version {}", appearance.version));
        }
        Ok(appearance)
    }
}

/// The page with these options. A change counts at once.
pub(crate) fn show(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.label("Colors");
    let before = ctx.options(|options| options.theme_preference);
    let mut theme = before;
    ui.horizontal_wrapped(|ui| {
        for (choice, title) in [
            (ThemePreference::System, "As the system"),
            (ThemePreference::Light, "Light"),
            (ThemePreference::Dark, "Dark"),
        ] {
            ui.radio_value(&mut theme, choice, title);
        }
    });
    if theme != before {
        ctx.set_theme(theme);
    }
    ui.add_space(12.0);
    ui.label("Size of the interface");
    let size = percent(&ctx);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Smaller").clicked() {
            Zoom::Smaller.apply(&ctx);
        }
        ui.label(format!("{size} %"));
        if ui.button("Larger").clicked() {
            Zoom::Larger.apply(&ctx);
        }
        let reset = Button::new("Reset");
        if ui.add_enabled(size != 100, reset).clicked() {
            Zoom::Normal.apply(&ctx);
        }
    });
    let [larger, smaller, reset] = Zoom::ALL.map(|zoom| ctx.format_shortcut(&zoom.keys()));
    ui.weak(format!("{smaller}, {larger} and {reset} do the same."));
}

fn percent(ctx: &Context) -> u16 {
    let (min, max) = SIZE;
    let percent = (ctx.zoom_factor() * 100.0).round().clamp(min, max);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is a whole number within the limits"
    )]
    let percent = percent as u16;
    percent
}

#[cfg(test)]
#[path = "appearance_tests.rs"]
mod appearance_tests;
