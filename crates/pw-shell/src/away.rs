//! Panels whose modules are not used at the moment, for example because the user has turned them off. They keep their
//! places until the modules are back.

use serde::{Deserialize, Serialize};

use crate::area::{Area, Neighbour, Window};
use crate::strip::Minimized;

/// A panel that is away, and where it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Away {
    pub(crate) panel: String,
    /// The tabs that it was among, in their order, along with itself.
    tabs: Vec<String>,
    /// Whether it was in front of them.
    active: bool,
    /// What was around them, from the inside to the outside.
    neighbours: Vec<Neighbour>,
    /// Position and size, if it was in a window of its own.
    window: Option<([f32; 2], [f32; 2])>,
    /// Whether it was in the strip.
    minimized: bool,
}

impl Away {
    /// Notes where a panel is in the main part of the window. `None` if it is not there.
    pub(crate) fn of(area: &Area, panel_id: &str) -> Option<Self> {
        let (tabs, active) = area.tabs_with(panel_id)?;
        Some(Self {
            panel: panel_id.to_owned(),
            tabs: tabs.to_vec(),
            active,
            neighbours: area.neighbours(panel_id)?,
            window: None,
            minimized: false,
        })
    }

    pub(crate) fn in_window(window: &Window, panel_id: &str) -> Option<Self> {
        Some(Self {
            window: Some((window.position, window.size)),
            ..Self::of(&window.area, panel_id)?
        })
    }

    pub(crate) fn in_strip(minimized: &Minimized, panel_id: &str) -> Option<Self> {
        let mut away = match minimized {
            Minimized::Window(window) => Self::in_window(window, panel_id)?,
            Minimized::Docked { area, .. } => Self::of(area, panel_id)?,
        };
        if let Minimized::Docked { neighbours, .. } = minimized {
            away.neighbours.extend_from_slice(neighbours);
        }
        Some(away.minimized())
    }

    /// The same, but it comes back into the strip.
    pub(crate) fn minimized(self) -> Self {
        Self {
            minimized: true,
            ..self
        }
    }

    /// Puts the panel back. Returns it if there is no place for it.
    pub(crate) fn bring_back(
        self,
        main: &mut Option<Area>,
        windows: &mut Vec<Window>,
        strip: &mut Vec<Minimized>,
    ) -> Result<(), String> {
        let add = |area: &mut Area| area.add_tab(&self.panel, &self.tabs, self.active);
        // The tabs that it was among may be elsewhere now.
        let is_back = if self.minimized {
            strip.iter_mut().any(|minimized| add(minimized.area_mut()))
        } else {
            let windows = windows.iter_mut().map(|window| &mut window.area);
            main.iter_mut().chain(windows).any(add)
        };
        if is_back {
            return Ok(());
        }
        let area = Area::Tabs {
            panels: vec![self.panel],
            active: 0,
        };
        let Some((position, size)) = self.window else {
            if self.minimized {
                let neighbours = self.neighbours;
                strip.push(Minimized::Docked { area, neighbours });
                return Ok(());
            }
            let Some(main) = main else {
                *main = Some(area);
                return Ok(());
            };
            let rest = main.insert(area, &self.neighbours);
            return rest.map_err(|area| area.first_tabs().concat());
        };
        let mut area = area;
        if !self.minimized {
            for window in &mut *windows {
                match window.area.insert(area, &self.neighbours) {
                    Ok(()) => return Ok(()),
                    Err(rest) => area = rest,
                }
            }
        }
        let window = Window {
            position,
            size,
            area,
        };
        if self.minimized {
            strip.push(Minimized::Window(window));
        } else {
            windows.push(window);
        }
        Ok(())
    }
}
