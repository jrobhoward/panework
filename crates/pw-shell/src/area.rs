//! Parts of the shell's window with tabs, as they are saved.

use std::mem;

use egui::epaint::MarginF32;
use egui::{Pos2, Rect, Vec2};
use egui_dock::{DockState, Node, NodeIndex, Split, SurfaceIndex, TabIndex, Tree};
use serde::{Deserialize, Serialize};

/// How often areas can be divided. The space `egui_dock` needs doubles with each level.
const MAX_DEPTH: usize = 10;
/// Smallest and largest share of the first part.
const FRACTION: (f32, f32) = (0.05, 0.95);
/// Smallest and largest size of a window, and farthest position, in points.
const WINDOW_SIZE: (f32, f32) = (80.0, 10_000.0);
const MAX_POSITION: f32 = 10_000.0;

/// A part of the window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Area {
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Window {
    pub(crate) position: [f32; 2],
    pub(crate) size: [f32; 2],
    pub(crate) area: Area,
}

/// Where a panel is, seen from what is beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Neighbour {
    /// The panels beside it.
    panels: Vec<String>,
    /// Whether they are beside it, and not above or below.
    columns: bool,
    /// Whether the panel is left of them or above them.
    first: bool,
    /// Share of the first part, as in [`Area::Split`].
    fraction: f32,
}

impl Window {
    /// Like [`Area::retain`].
    pub(crate) fn retain(self, keep: &mut impl FnMut(&String) -> bool) -> Option<Self> {
        let area = self.area.retain(keep)?;
        Some(Self { area, ..self })
    }

    /// Describes a window that was drawn before. `frame` is the space that it has around its content.
    pub(crate) fn of(tree: &Tree<String>, frame: MarginF32) -> Option<Self> {
        // The window's own state has a rectangle too, but `egui_dock` 0.23 never sets it.
        let rect = tree.root_node().and_then(Node::rect);
        // Without one, it was not drawn yet. Its panels are in the View menu.
        let rect = rect.filter(|rect| rect.is_finite() && rect.is_positive())?;
        Some(Self {
            position: (rect + frame).min.into(),
            size: (rect + frame).size().into(),
            area: Area::of(tree)?,
        })
    }

    /// Adds the window to `dock`. Returns where it belongs, which has to be told to `egui_dock`.
    pub(crate) fn build(&self, dock: &mut DockState<String>) -> (SurfaceIndex, Rect) {
        let surface = dock.add_window(self.area.first_tabs());
        self.area.replace(&mut dock[surface]);
        let limit = Pos2::new(MAX_POSITION, MAX_POSITION);
        let position = Pos2::from(self.position).clamp(Pos2::ZERO, limit);
        let (min, max) = WINDOW_SIZE;
        let size = Vec2::from(self.size).clamp(Vec2::splat(min), Vec2::splat(max));
        (surface, Rect::from_min_size(position, size))
    }
}

impl Area {
    /// `None` if there are no tabs.
    pub(crate) fn of(tree: &Tree<String>) -> Option<Self> {
        Self::at(tree, NodeIndex::root())
    }

    fn at(tree: &Tree<String>, index: NodeIndex) -> Option<Self> {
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
        let first = Self::at(tree, index.left());
        let second = Self::at(tree, index.right());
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
    pub(crate) fn retain(self, keep: &mut impl FnMut(&String) -> bool) -> Option<Self> {
        self.retain_at(keep, 0)
    }

    fn retain_at(self, keep: &mut impl FnMut(&String) -> bool, depth: usize) -> Option<Self> {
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
                let first = parts.0.retain_at(keep, depth + 1);
                let second = parts.1.retain_at(keep, depth + 1);
                match (first, second) {
                    (Some(first), Some(second)) => Some(Self::Split {
                        columns,
                        fraction: fraction.clamp(FRACTION.0, FRACTION.1),
                        parts: Box::new((first, second)),
                    }),
                    (first, second) => first.or(second),
                }
            }
        }
    }

    /// The tabs that a panel is among, along with itself, and whether it is in front. `None` if it is not here.
    pub(crate) fn tabs_with(&self, panel_id: &str) -> Option<(&[String], bool)> {
        match self {
            Self::Tabs { panels, active } => {
                let place = panels.iter().position(|id| id == panel_id)?;
                Some((panels, place == *active))
            }
            Self::Split { parts, .. } => {
                let first = parts.0.tabs_with(panel_id);
                first.or_else(|| parts.1.tabs_with(panel_id))
            }
        }
    }

    /// Adds a panel to the tabs that it was among before, if one of them is here. `tabs` are all of them, in their order
    /// and with the panel, and `in_front` says whether it was in front. Returns whether it was added.
    pub(crate) fn add_tab(&mut self, panel_id: &str, tabs: &[String], in_front: bool) -> bool {
        let (panels, active) = match self {
            Self::Tabs { panels, active } => (panels, active),
            Self::Split { parts, .. } => {
                return parts.0.add_tab(panel_id, tabs, in_front)
                    || parts.1.add_tab(panel_id, tabs, in_front);
            }
        };
        let Some(old) = tabs.iter().position(|id| id == panel_id) else {
            return false;
        };
        let here = |id: &String| panels.iter().position(|panel| panel == id);
        // After the nearest one that was before it, or before the nearest one that was after it.
        let before = tabs[..old].iter().rev().find_map(here);
        let after = || tabs[old + 1..].iter().find_map(here);
        let Some(place) = before.map(|place| place + 1).or_else(after) else {
            return false;
        };
        panels.insert(place, panel_id.to_owned());
        if in_front {
            *active = place;
        } else if place <= *active {
            *active += 1;
        }
        true
    }

    /// The IDs of all panels in it.
    pub(crate) fn panels(&self) -> Vec<&String> {
        match self {
            Self::Tabs { panels, .. } => panels.iter().collect(),
            Self::Split { parts, .. } => {
                let mut panels = parts.0.panels();
                panels.extend(parts.1.panels());
                panels
            }
        }
    }

    /// What is around the panel, from the inside to the outside. `None` if it is not here.
    pub(crate) fn neighbours(&self, panel_id: &str) -> Option<Vec<Neighbour>> {
        let (columns, fraction, parts) = match self {
            Self::Tabs { panels, .. } => {
                return panels.iter().any(|id| id == panel_id).then(Vec::new);
            }
            Self::Split {
                columns,
                fraction,
                parts,
            } => (*columns, *fraction, parts),
        };
        let first = parts.0.neighbours(panel_id);
        let (mut neighbours, other, first) = match first {
            Some(neighbours) => (neighbours, &parts.1, true),
            None => (parts.1.neighbours(panel_id)?, &parts.0, false),
        };
        neighbours.push(Neighbour {
            panels: other.panels().into_iter().cloned().collect(),
            columns,
            first,
            fraction,
        });
        Some(neighbours)
    }

    /// Puts `new` beside the nearest of its old neighbours that are still here. Returns it if there are none, or if
    /// everything would be divided too often.
    pub(crate) fn insert(&mut self, new: Self, neighbours: &[Neighbour]) -> Result<(), Self> {
        if self.depth() + new.depth() >= MAX_DEPTH {
            return Err(new);
        }
        let here = self.panels();
        let nearest = neighbours.iter().find_map(|neighbour| {
            let panels = neighbour.panels.iter();
            let panels: Vec<String> = panels.filter(|id| here.contains(id)).cloned().collect();
            (!panels.is_empty()).then_some((neighbour, panels))
        });
        let Some((neighbour, panels)) = nearest else {
            return Err(new);
        };
        let old = self.smallest_with(&panels);
        let none = Self::Tabs {
            panels: Vec::new(),
            active: 0,
        };
        let parts = (new, mem::replace(old, none));
        let parts = if neighbour.first {
            parts
        } else {
            (parts.1, parts.0)
        };
        *old = Self::Split {
            columns: neighbour.columns,
            fraction: neighbour.fraction.clamp(FRACTION.0, FRACTION.1),
            parts: Box::new(parts),
        };
        Ok(())
    }

    /// The smallest part that has all of these panels, which have to be here.
    fn smallest_with(&mut self, panels: &[String]) -> &mut Self {
        let has_all = |area: &Self| {
            let here = area.panels();
            panels.iter().all(|id| here.contains(&id))
        };
        let in_first = match &*self {
            Self::Split { parts, .. } if has_all(&parts.0) => Some(true),
            Self::Split { parts, .. } if has_all(&parts.1) => Some(false),
            _ => None,
        };
        match (self, in_first) {
            (Self::Split { parts, .. }, Some(true)) => parts.0.smallest_with(panels),
            (Self::Split { parts, .. }, Some(false)) => parts.1.smallest_with(panels),
            (area, _) => area,
        }
    }

    /// How often it is divided at most.
    fn depth(&self) -> usize {
        match self {
            Self::Tabs { .. } => 0,
            Self::Split { parts, .. } => 1 + parts.0.depth().max(parts.1.depth()),
        }
    }

    /// The tabs of the first area that is not divided.
    pub(crate) fn first_tabs(&self) -> Vec<String> {
        match self {
            Self::Tabs { panels, .. } => panels.clone(),
            Self::Split { parts, .. } => parts.0.first_tabs(),
        }
    }

    /// Makes this the whole `tree`.
    pub(crate) fn replace(&self, tree: &mut Tree<String>) {
        *tree = Tree::new(self.first_tabs());
        self.build(tree, NodeIndex::root());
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
#[path = "area_tests.rs"]
mod area_tests;
