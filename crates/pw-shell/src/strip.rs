//! The panels that the user has put away. They are not in the dock, but not closed either.

use egui::epaint::MarginF32;
use egui::{Button, Ui};
use egui_dock::{DockState, NodeIndex, NodePath, Surface, Tree};
use serde::{Deserialize, Serialize};

use crate::area::{Area, Neighbour, Window};
use crate::layout::Positions;

/// Most characters of a title on a button.
const TITLE_LENGTH: usize = 32;

/// The minimized panels, in the order in which that happened. Those that were together stay together.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Strip(pub(crate) Vec<Minimized>);

/// What was minimized at once, and where it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Minimized {
    Window(Window),
    /// Tabs that were not in a window of their own.
    Docked {
        area: Area,
        /// What was around them, from the inside to the outside. Those in the strip count too.
        neighbours: Vec<Neighbour>,
    },
}

/// What the user wants with a minimized panel, by ID.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Wanted {
    Back(String),
    Closed(String),
}

impl Strip {
    /// Adds a panel that has no place to go back to. It goes where its manifest wants it then.
    pub(crate) fn add(&mut self, panel_id: String) {
        let area = Area::Tabs {
            panels: vec![panel_id],
            active: 0,
        };
        let neighbours = Vec::new();
        self.0.push(Minimized::Docked { area, neighbours });
    }

    #[cfg(test)]
    pub(crate) fn push(&mut self, minimized: Minimized) {
        self.0.push(minimized);
    }

    /// Takes the tabs at `path` out of `dock`. Those in a floating window come with the whole window. `frame` is the space
    /// that a window has around its content. Returns whether that was possible.
    pub(crate) fn minimize(
        &mut self,
        dock: &mut DockState<String>,
        path: NodePath,
        frame: MarginF32,
    ) -> bool {
        let minimized = if path.surface.is_main() {
            self.take_docked(dock.main_surface_mut(), path.node)
        } else {
            let tree = dock.get_surface(path.surface).and_then(Surface::node_tree);
            let window = tree.and_then(|tree| Window::of(tree, frame));
            if window.is_some() {
                dock.remove_surface(path.surface);
            }
            window.map(Minimized::Window)
        };
        let Some(minimized) = minimized else {
            return false;
        };
        self.0.push(minimized);
        true
    }

    fn take_docked(&self, main: &mut Tree<String>, node: NodeIndex) -> Option<Minimized> {
        let leaf = main.leaf(node).ok()?;
        let area = Area::Tabs {
            panels: leaf.tabs.clone(),
            active: leaf.active.0,
        };
        let neighbours = self.as_if_docked(main)?.neighbours(leaf.tabs.first()?)?;
        main.remove_leaf(node);
        if let Some(rest) = Area::of(main) {
            // egui_dock remembers that something in it was folded.
            rest.replace(main);
        }
        Some(Minimized::Docked { area, neighbours })
    }

    /// Describes `main` as if nothing was minimized. Otherwise, two neighbours would not know of each other if both are.
    fn as_if_docked(&self, main: &Tree<String>) -> Option<Area> {
        let mut all = Area::of(main)?;
        // The last one comes first, since the others may have been beside it.
        for minimized in self.0.iter().rev() {
            if let Minimized::Docked { area, neighbours } = minimized {
                // One that was beside nothing of this is not missed.
                let _ = all.insert(area.clone(), neighbours);
            }
        }
        Some(all)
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
    pub(crate) fn retain(&mut self, keep: &mut impl FnMut(&String) -> bool) {
        let all = std::mem::take(&mut self.0);
        self.0 = all
            .into_iter()
            .filter_map(|minimized| minimized.retain(keep))
            .collect();
    }

    /// Shows a button for each panel at the lower edge of `ui`, if there are any. Returns what the user wants with one.
    pub(crate) fn show(&self, ui: &mut Ui, title: impl Fn(&str) -> String) -> Option<Wanted> {
        if self.0.is_empty() {
            return None;
        }
        let mut wanted = None;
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
                        let button = button.on_hover_text(title);
                        // As on a tab.
                        let mut closed = button.middle_clicked();
                        button.context_menu(|ui| closed |= ui.button("Close").clicked());
                        if closed {
                            wanted = Some(Wanted::Closed(id.clone()));
                        } else if button.clicked() {
                            wanted = Some(Wanted::Back(id.clone()));
                        }
                    }
                }
            });
        });
        wanted
    }
}

impl Minimized {
    pub(crate) fn panels(&self) -> Vec<&String> {
        match self {
            Self::Window(window) => window.area.panels(),
            Self::Docked { area, .. } => area.panels(),
        }
    }

    pub(crate) fn area_mut(&mut self) -> &mut Area {
        match self {
            Self::Window(window) => &mut window.area,
            Self::Docked { area, .. } => area,
        }
    }

    fn retain(self, keep: &mut impl FnMut(&String) -> bool) -> Option<Self> {
        match self {
            Self::Window(window) => window.retain(keep).map(Self::Window),
            Self::Docked { area, neighbours } => {
                let area = area.retain(keep)?;
                Some(Self::Docked { area, neighbours })
            }
        }
    }

    /// Puts the panels back into `dock`. Those in a window of their own also have a place in `positions` afterwards.
    /// Returns the panels for which there is no place, because nothing of what was beside them is there.
    pub(crate) fn restore(
        self,
        dock: &mut DockState<String>,
        positions: &mut Positions,
    ) -> Vec<String> {
        let (area, neighbours) = match self {
            Self::Window(window) => {
                positions.add(window.build(dock));
                return Vec::new();
            }
            Self::Docked { area, neighbours } => (area, neighbours),
        };
        let main = dock.main_surface_mut();
        let Some(mut all) = Area::of(main) else {
            area.replace(main);
            return Vec::new();
        };
        match all.insert(area, &neighbours) {
            Ok(()) => {
                all.replace(main);
                Vec::new()
            }
            Err(area) => area.panels().into_iter().cloned().collect(),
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
