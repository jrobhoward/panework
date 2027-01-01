//! The panels that the user has put away. They are not in the dock, but not closed either.

use egui::{Button, Ui};
use egui_dock::DockState;
use serde::{Deserialize, Serialize};

use crate::area::Window;
use crate::layout::Positions;

/// Most characters of a title on a button.
const TITLE_LENGTH: usize = 32;

/// The minimized panels, in the order in which that happened. Those that were together stay together.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Strip(Vec<Minimized>);

/// What was minimized at once, and where it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Minimized {
    Window(Window),
}

impl Strip {
    pub(crate) fn add(&mut self, minimized: Minimized) {
        self.0.push(minimized);
    }

    /// The IDs of all panels in it.
    pub(crate) fn panels(&self) -> impl Iterator<Item = &String> {
        self.0.iter().flat_map(Minimized::panels)
    }

    pub(crate) fn contains(&self, panel_id: &str) -> bool {
        self.panels().any(|id| id == panel_id)
    }

    /// Takes the panel out, along with those that were minimized with it.
    pub(crate) fn take(&mut self, panel_id: &str) -> Option<Minimized> {
        let has_panel = |minimized: &Minimized| minimized.panels().iter().any(|id| *id == panel_id);
        let place = self.0.iter().position(has_panel)?;
        Some(self.0.remove(place))
    }

    /// Leaves out panels.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&String) -> bool) {
        let all = std::mem::take(&mut self.0);
        self.0 = all
            .into_iter()
            .filter_map(|minimized| minimized.retain(&mut keep))
            .collect();
    }

    /// Shows a button for each panel at the lower edge of `ui`, if there are any. Returns the ID of the panel that the
    /// user wants back.
    pub(crate) fn show(&self, ui: &mut Ui, title: impl Fn(&str) -> String) -> Option<String> {
        if self.0.is_empty() {
            return None;
        }
        let mut chosen = None;
        let bar = egui::Panel::bottom("minimized panels").resizable(false);
        bar.show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (index, minimized) in self.0.iter().enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    for id in minimized.panels() {
                        let title = title(id);
                        let button = Button::new(shorten(&title)).small();
                        let button = ui.push_id(id, |ui| ui.add(button)).inner;
                        if button.on_hover_text(title).clicked() {
                            chosen = Some(id.clone());
                        }
                    }
                }
            });
        });
        chosen
    }
}

impl Minimized {
    fn panels(&self) -> Vec<&String> {
        match self {
            Self::Window(window) => window.area.panels(),
        }
    }

    fn retain(self, keep: &mut impl FnMut(&String) -> bool) -> Option<Self> {
        match self {
            Self::Window(window) => window.retain(keep).map(Self::Window),
        }
    }

    /// Puts the panels back into `dock`. Those in a window of their own also have a place in `positions` afterwards.
    pub(crate) fn restore(self, dock: &mut DockState<String>, positions: &mut Positions) {
        match self {
            Self::Window(window) => positions.add(window.build(dock)),
        }
    }
}

/// Cuts off a long title.
fn shorten(title: &str) -> String {
    if title.chars().count() <= TITLE_LENGTH {
        return title.to_owned();
    }
    let start: String = title.chars().take(TITLE_LENGTH - 1).collect();
    format!("{}…", start.trim_end())
}

#[cfg(test)]
#[path = "strip_tests.rs"]
mod strip_tests;
