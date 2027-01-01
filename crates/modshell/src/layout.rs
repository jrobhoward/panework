//! The open tabs and their places, as they are saved.
//!
//! `egui_dock` can save its state itself, but trusts what it reads: a damaged file could make it panic
//! at each start. Here, the state is built anew from a description, so any description gives a usable one.

use std::collections::{BTreeMap, HashSet};

use egui::epaint::MarginF32;
use egui::{Pos2, Rect, Vec2};
use egui_dock::{DockState, Node, NodeIndex, Split, Surface, SurfaceIndex, TabIndex, Tree};
use serde::{Deserialize, Serialize};

use crate::main_window::WindowSize;

const VERSION: u32 = 1;
/// How often areas can be divided. The space `egui_dock` needs doubles with each level.
const MAX_DEPTH: usize = 10;
/// Most windows that are opened again.
const MAX_WINDOWS: usize = 32;
/// Smallest and largest size of a window, and farthest position, in points.
const WINDOW_SIZE: (f32, f32) = (80.0, 10_000.0);
const MAX_POSITION: f32 = 10_000.0;

/// What is saved.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layout {
    version: u32,
    /// The size of the shell's window. Older files have none.
    #[serde(default)]
    main_window: Option<WindowSize>,
    /// `None` if all panels are closed or in windows of their own.
    main: Option<Area>,
    windows: Vec<Window>,
    /// All panels there were, open or not. A panel that is not among them is new.
    known: Vec<String>,
    /// Titles that modules have set for open panels, so that tabs have them before the modules are loaded.
    /// Older files have none.
    #[serde(default)]
    titles: BTreeMap<String, String>,
}

/// Where restored windows belong.
#[derive(Debug, Default)]
pub(crate) struct Positions(Vec<(SurfaceIndex, Rect)>);

impl Positions {
    /// Puts the windows there. Needed before the first frame and again after it: egui moves a new window
    /// so that it fits on the screen, but guesses its size at first. Also needed if the shell's window grows after
    /// that.
    pub(crate) fn apply(&self, dock: &mut DockState<String>) {
        for (surface, place) in &self.0 {
            if let Some(Surface::Window(_, state)) = dock.get_surface_mut(*surface) {
                state.set_position(place.min).set_size(place.size());
            }
        }
    }
}

/// A part of the window.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Area {
    Tabs {
        panels: Vec<String>,
        active: usize,
    },
    Split {
        /// Whether the parts are side by side.
        columns: bool,
        /// Share of the first part, which is the left or upper one.
        fraction: f32,
        parts: Box<(Area, Area)>,
    },
}

/// A window within the shell's window.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Window {
    position: [f32; 2],
    size: [f32; 2],
    area: Area,
}

impl Layout {
    /// Describes `dock`. `known` are the IDs of all panels. `frame` is the space that a window
    /// has around its content.
    pub(crate) fn of(
        main_window: WindowSize,
        dock: &DockState<String>,
        frame: MarginF32,
        known: Vec<String>,
        title: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let open = dock.iter_all_tabs().map(|(_, id)| id);
        let titles = open.filter_map(|id| Some((id.clone(), title(id)?)));
        let titles = titles.collect();
        let mut main = None;
        let mut windows = Vec::new();
        for surface in dock.iter_surfaces() {
            match surface {
                Surface::Main(tree) => main = Area::of(tree, NodeIndex::root()),
                Surface::Window(tree, _) => {
                    // The window's own state has a rectangle too, but `egui_dock` 0.23 never sets it.
                    let rect = tree.root_node().and_then(Node::rect);
                    // Without one, it was not drawn yet. Its panels are in the View menu.
                    let rect = rect.filter(|rect| rect.is_finite() && rect.is_positive());
                    let area = Area::of(tree, NodeIndex::root());
                    windows.extend(rect.zip(area).map(|(rect, area)| Window {
                        position: (rect + frame).min.into(),
                        size: (rect + frame).size().into(),
                        area,
                    }));
                }
                Surface::Empty => {}
            }
        }
        Self {
            version: VERSION,
            main_window: Some(main_window),
            main,
            windows,
            known,
            titles,
        }
    }

    /// The size that the shell's window had.
    pub(crate) fn main_window(&self) -> WindowSize {
        self.main_window.clone().unwrap_or_default()
    }

    /// The titles that modules had set for open panels, by ID.
    pub(crate) fn titles(&self) -> &BTreeMap<String, String> {
        &self.titles
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|error| error.to_string())
    }

    pub(crate) fn decode(json: &[u8]) -> Result<Self, String> {
        let layout: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
        if layout.version != VERSION {
            return Err(format!("it has the unknown version {}", layout.version));
        }
        Ok(layout)
    }

    /// Whether the panel was there when this was saved.
    pub(crate) fn knows(&self, panel_id: &str) -> bool {
        self.known.iter().any(|known| known == panel_id)
    }

    /// Builds the state again, without panels that `exists` rejects.
    pub(crate) fn into_dock(self, exists: impl Fn(&str) -> bool) -> (DockState<String>, Positions) {
        let mut seen = HashSet::new();
        // egui needs a unique ID for each tab.
        let mut keep = |id: &String| exists(id) && seen.insert(id.clone());
        let mut dock = DockState::new(Vec::new());
        if let Some(area) = self.main.and_then(|area| area.retain(&mut keep, 0)) {
            dock = DockState::new(area.first_tabs());
            area.build(dock.main_surface_mut(), NodeIndex::root());
        }
        let mut positions = Positions::default();
        for window in self.windows.into_iter().take(MAX_WINDOWS) {
            let Some(area) = window.area.retain(&mut keep, 0) else {
                continue;
            };
            let surface = dock.add_window(area.first_tabs());
            area.build(&mut dock[surface], NodeIndex::root());
            let limit = Pos2::new(MAX_POSITION, MAX_POSITION);
            let position = Pos2::from(window.position).clamp(Pos2::ZERO, limit);
            let (min, max) = WINDOW_SIZE;
            let size = Vec2::from(window.size).clamp(Vec2::splat(min), Vec2::splat(max));
            let place = Rect::from_min_size(position, size);
            positions.0.push((surface, place));
        }
        positions.apply(&mut dock);
        (dock, positions)
    }
}

impl Area {
    /// `None` if there are no tabs.
    fn of(tree: &Tree<String>, index: NodeIndex) -> Option<Self> {
        if index.0 >= tree.len() {
            return None;
        }
        let (columns, split) = match &tree[index] {
            Node::Empty => return None,
            Node::Leaf(leaf) => {
                return (!leaf.tabs.is_empty()).then(|| Self::Tabs {
                    panels: leaf.tabs.clone(),
                    active: leaf.active.0,
                });
            }
            Node::Horizontal(split) => (true, split),
            Node::Vertical(split) => (false, split),
        };
        let first = Self::of(tree, index.left());
        let second = Self::of(tree, index.right());
        match (first, second) {
            (Some(first), Some(second)) => Some(Self::Split {
                columns,
                fraction: split.fraction,
                parts: Box::new((first, second)),
            }),
            (first, second) => first.or(second),
        }
    }

    /// Leaves out panels, and then areas without any. Everything that is left can be built.
    fn retain(self, keep: &mut impl FnMut(&String) -> bool, depth: usize) -> Option<Self> {
        match self {
            Self::Tabs { panels, active } => {
                let shown = panels.get(active).cloned();
                let mut panels = panels;
                panels.retain(&mut *keep);
                let active = panels.iter().position(|id| Some(id) == shown.as_ref());
                (!panels.is_empty()).then(|| Self::Tabs {
                    panels,
                    active: active.unwrap_or_default(),
                })
            }
            Self::Split { .. } if depth >= MAX_DEPTH => None,
            Self::Split {
                columns,
                fraction,
                parts,
            } => {
                let first = parts.0.retain(keep, depth + 1);
                let second = parts.1.retain(keep, depth + 1);
                match (first, second) {
                    (Some(first), Some(second)) => Some(Self::Split {
                        columns,
                        fraction: fraction.clamp(0.05, 0.95),
                        parts: Box::new((first, second)),
                    }),
                    (first, second) => first.or(second),
                }
            }
        }
    }

    /// The tabs of the first area that is not divided.
    fn first_tabs(&self) -> Vec<String> {
        match self {
            Self::Tabs { panels, .. } => panels.clone(),
            Self::Split { parts, .. } => parts.0.first_tabs(),
        }
    }

    /// Divides the node at `index`, which has the first tabs already.
    fn build(&self, tree: &mut Tree<String>, index: NodeIndex) {
        match self {
            Self::Tabs { active, .. } => {
                // Can't fail, since `active` was checked. The first tab would be shown otherwise.
                let _ = tree.set_active_tab(index, TabIndex(*active));
            }
            Self::Split {
                columns,
                fraction,
                parts,
            } => {
                let split = if *columns { Split::Right } else { Split::Below };
                let tabs = parts.1.first_tabs();
                let [first, second] = tree.split_tabs(index, split, *fraction, tabs);
                parts.0.build(tree, first);
                parts.1.build(tree, second);
            }
        }
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;
