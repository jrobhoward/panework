//! The open tabs and their places, as they are saved.
//!
//! `egui_dock` can save its state itself, but trusts what it reads: a damaged file could make it panic
//! at each start. Here, the state is built anew from a description, so any description gives a usable one.

use std::collections::{BTreeMap, HashSet};

use egui::Rect;
use egui::epaint::MarginF32;
use egui_dock::{DockState, Surface, SurfaceIndex};
use serde::{Deserialize, Serialize};

use crate::area::{Area, Window};
use crate::away::Away;
use crate::main_window::WindowSize;
use crate::strip::Strip;

const VERSION: u32 = 1;
/// Most windows that are opened again.
const MAX_WINDOWS: usize = 32;

/// What is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layout {
    version: u32,
    /// The size of the shell's window. Older files have none.
    #[serde(default)]
    main_window: Option<WindowSize>,
    /// `None` if all panels are closed or in windows of their own.
    main: Option<Area>,
    windows: Vec<Window>,
    /// The panels that the user has put away. Older files have none.
    #[serde(default)]
    minimized: Strip,
    /// The panels of modules that were not used. Older files have none.
    #[serde(default)]
    away: Vec<Away>,
    /// All panels there were, open or not. A panel that is not among them is new.
    known: Vec<String>,
    /// Titles that modules have set for panels, so that tabs have them before the modules are loaded.
    /// Older files have none.
    #[serde(default)]
    titles: BTreeMap<String, String>,
}

/// The panels as they were when they were saved.
pub(crate) struct Restored {
    pub(crate) dock: DockState<String>,
    pub(crate) positions: Positions,
    pub(crate) strip: Strip,
    /// Those that can't be shown, because their modules are not used.
    pub(crate) away: Vec<Away>,
    /// Those that can be shown again, but have no place.
    pub(crate) without_place: Vec<String>,
}

impl Default for Restored {
    /// Without any panel.
    fn default() -> Self {
        let mut dock = DockState::new(Vec::new());
        // egui_dock calls it "Collapse leaf". Only screen readers say it.
        "Minimize".clone_into(&mut dock.translations.accessibility.collapse_button);
        Self {
            dock,
            positions: Positions::default(),
            strip: Strip::default(),
            away: Vec::new(),
            without_place: Vec::new(),
        }
    }
}

/// Where restored windows belong.
#[derive(Debug, Default)]
pub(crate) struct Positions(Vec<(SurfaceIndex, Rect)>);

impl Positions {
    pub(crate) fn add(&mut self, window: (SurfaceIndex, Rect)) {
        self.0.push(window);
    }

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

impl Layout {
    /// Describes `dock`. `known` are the IDs of all panels, and `titles` are those that modules have set. `frame` is the
    /// space that a window has around its content.
    pub(crate) fn of(
        main_window: WindowSize,
        dock: &DockState<String>,
        strip: &Strip,
        away: Vec<Away>,
        frame: MarginF32,
        known: Vec<String>,
        titles: BTreeMap<String, String>,
    ) -> Self {
        let mut main = None;
        let mut windows = Vec::new();
        for surface in dock.iter_surfaces() {
            match surface {
                Surface::Main(tree) => main = Area::of(tree),
                Surface::Window(tree, _) => windows.extend(Window::of(tree, frame)),
                Surface::Empty => {}
            }
        }
        Self {
            version: VERSION,
            main_window: Some(main_window),
            main,
            windows,
            minimized: strip.clone(),
            away,
            known,
            titles,
        }
    }

    /// The size that the shell's window had.
    pub(crate) fn main_window(&self) -> WindowSize {
        self.main_window.clone().unwrap_or_default()
    }

    /// The titles that modules had set for panels, by ID.
    pub(crate) fn titles(&self) -> &BTreeMap<String, String> {
        &self.titles
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|error| error.to_string())
    }

    pub(crate) fn decode(json: &[u8]) -> Result<Self, String> {
        let layout: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
        layout.check()?;
        Ok(layout)
    }

    /// Says whether it is one that this version of the shell knows.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!("it has the unknown version {}", self.version));
        }
        Ok(())
    }

    /// The IDs of all panels there were, open or not.
    pub(crate) fn known(&self) -> &[String] {
        &self.known
    }

    /// The IDs of all panels in it, also of those in the strip, and of those whose modules were not used.
    pub(crate) fn panels(&self) -> Vec<&String> {
        let windows = self.windows.iter().map(|window| &window.area);
        let areas = self.main.iter().chain(windows);
        let panels = areas.flat_map(Area::panels);
        let away = self.away.iter().map(|away| &away.panel);
        panels.chain(self.minimized.panels()).chain(away).collect()
    }

    /// Leaves out panels.
    pub(crate) fn retain(&mut self, keep: &mut impl FnMut(&String) -> bool) {
        self.main = self.main.take().and_then(|area| area.retain(keep));
        let windows = std::mem::take(&mut self.windows).into_iter();
        self.windows = windows.filter_map(|window| window.retain(keep)).collect();
        self.minimized.retain(keep);
        self.away.retain(|away| keep(&away.panel));
    }

    /// Takes out the panels for which `is_away` is true, and notes where they were.
    fn send_away(&mut self, is_away: &impl Fn(&str) -> bool) {
        // Those that were away before stay so.
        let mut away = std::mem::take(&mut self.away);
        // All of them before one is gone, so that they know of each other.
        if let Some(main) = &self.main {
            let gone = main.panels().into_iter().filter(|id| is_away(id));
            away.extend(gone.filter_map(|id| Away::of(main, id)));
        }
        for window in &self.windows {
            let gone = window.area.panels().into_iter().filter(|id| is_away(id));
            away.extend(gone.filter_map(|id| Away::in_window(window, id)));
        }
        for minimized in &self.minimized.0 {
            let gone = minimized.panels().into_iter().filter(|id| is_away(id));
            away.extend(gone.filter_map(|id| Away::in_strip(minimized, id)));
        }
        self.retain(&mut |id| !is_away(id));
        self.away = away;
    }

    /// Puts back the panels that were away and exist again. Returns those for which there is no place.
    fn bring_back(&mut self, exists: &impl Fn(&str) -> bool) -> Vec<String> {
        let away = std::mem::take(&mut self.away).into_iter();
        let (back, away): (Vec<Away>, _) = away.partition(|away| exists(&away.panel));
        self.away = away;
        let mut without_place = Vec::new();
        for panel in back {
            let strip = &mut self.minimized.0;
            let result = panel.bring_back(&mut self.main, &mut self.windows, strip);
            without_place.extend(result.err());
        }
        without_place
    }

    /// Whether the panel was there when this was saved.
    pub(crate) fn knows(&self, panel_id: &str) -> bool {
        self.known.iter().any(|known| known == panel_id)
    }

    /// Builds the state again, without panels that `exists` rejects. The places of those for which `is_away` is true are
    /// kept until they exist again.
    pub(crate) fn restore(
        mut self,
        exists: impl Fn(&str) -> bool,
        is_away: impl Fn(&str) -> bool,
    ) -> Restored {
        let mut seen = HashSet::new();
        self.windows.truncate(MAX_WINDOWS);
        // egui needs a unique ID for each tab.
        self.retain(&mut |id| seen.insert(id.clone()));
        let without_place = self.bring_back(&exists);
        self.send_away(&is_away);
        let mut away = std::mem::take(&mut self.away);
        away.retain(|away| is_away(&away.panel));
        self.retain(&mut |id| exists(id));
        let mut restored = Restored::default();
        if let Some(area) = &self.main {
            area.replace(restored.dock.main_surface_mut());
        }
        for window in &self.windows {
            restored.positions.add(window.build(&mut restored.dock));
        }
        restored.positions.apply(&mut restored.dock);
        restored.strip = self.minimized;
        restored.away = away;
        restored.without_place = without_place;
        restored
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;
