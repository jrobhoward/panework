//! Parts of the shell's window with tabs, as they are saved.

use egui::epaint::MarginF32;
use egui::{Pos2, Rect, Vec2};
use egui_dock::{DockState, Node, NodeIndex, Split, SurfaceIndex, TabIndex, Tree};
use serde::{Deserialize, Serialize};

/// How often areas can be divided. The space `egui_dock` needs doubles with each level.
const MAX_DEPTH: usize = 10;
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
            area: Area::of(tree, NodeIndex::root())?,
        })
    }

    /// Adds the window to `dock`. Returns where it belongs, which has to be told to `egui_dock`.
    pub(crate) fn build(&self, dock: &mut DockState<String>) -> (SurfaceIndex, Rect) {
        let surface = dock.add_window(self.area.first_tabs());
        self.area.build(&mut dock[surface], NodeIndex::root());
        let limit = Pos2::new(MAX_POSITION, MAX_POSITION);
        let position = Pos2::from(self.position).clamp(Pos2::ZERO, limit);
        let (min, max) = WINDOW_SIZE;
        let size = Vec2::from(self.size).clamp(Vec2::splat(min), Vec2::splat(max));
        (surface, Rect::from_min_size(position, size))
    }
}

impl Area {
    /// `None` if there are no tabs.
    pub(crate) fn of(tree: &Tree<String>, index: NodeIndex) -> Option<Self> {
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
                        fraction: fraction.clamp(0.05, 0.95),
                        parts: Box::new((first, second)),
                    }),
                    (first, second) => first.or(second),
                }
            }
        }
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

    /// The tabs of the first area that is not divided.
    pub(crate) fn first_tabs(&self) -> Vec<String> {
        match self {
            Self::Tabs { panels, .. } => panels.clone(),
            Self::Split { parts, .. } => parts.0.first_tabs(),
        }
    }

    /// Divides the node at `index`, which has the first tabs already.
    pub(crate) fn build(&self, tree: &mut Tree<String>, index: NodeIndex) {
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
