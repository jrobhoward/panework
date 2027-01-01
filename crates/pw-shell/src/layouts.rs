//! The layouts that the user has saved under a name.

use serde::{Deserialize, Serialize};

use crate::layout::Layout;

const VERSION: u32 = 1;

/// What is saved.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layouts {
    version: u32,
    /// The name of the one that the program starts with. Without one, it starts as it was left.
    start: Option<String>,
    /// The name of the one that was saved or used last.
    last: Option<String>,
    layouts: Vec<Named>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Named {
    name: String,
    layout: Layout,
}

impl Default for Layouts {
    fn default() -> Self {
        Self {
            version: VERSION,
            start: None,
            last: None,
            layouts: Vec::new(),
        }
    }
}

impl Layouts {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|error| error.to_string())
    }

    pub(crate) fn decode(json: &[u8]) -> Result<Self, String> {
        let layouts: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
        if layouts.version != VERSION {
            return Err(format!("it has the unknown version {}", layouts.version));
        }
        for named in &layouts.layouts {
            named.layout.check()?;
        }
        Ok(layouts)
    }

    /// In the order in which they were saved first.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.layouts.iter().map(|named| named.name.as_str())
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = &Layout> {
        self.layouts.iter().map(|named| &named.layout)
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Layout> {
        let named = self.layouts.iter().find(|named| named.name == name);
        named.map(|named| &named.layout)
    }

    /// The name of the one that was saved or used last, if it is still there.
    pub(crate) fn last(&self) -> Option<&str> {
        self.last.as_deref().filter(|name| self.get(name).is_some())
    }

    pub(crate) fn set_last(&mut self, name: &str) {
        self.last = Some(name.to_owned());
    }

    /// The name of the one that the program starts with, if it is still there.
    pub(crate) fn start(&self) -> Option<&str> {
        self.start
            .as_deref()
            .filter(|name| self.get(name).is_some())
    }

    pub(crate) fn set_start(&mut self, name: Option<String>) {
        self.start = name;
    }

    /// Returns the one that had this name before.
    pub(crate) fn save(&mut self, name: &str, layout: Layout) -> Option<Layout> {
        self.set_last(name);
        let mut layouts = self.layouts.iter_mut();
        if let Some(named) = layouts.find(|named| named.name == name) {
            return Some(std::mem::replace(&mut named.layout, layout));
        }
        let name = name.to_owned();
        self.layouts.push(Named { name, layout });
        None
    }

    /// Returns what was deleted.
    pub(crate) fn delete(&mut self, name: &str) -> Option<Layout> {
        let place = self.layouts.iter().position(|named| named.name == name)?;
        if self.start.as_deref() == Some(name) {
            // Or else a new one with this name would be used at the start.
            self.start = None;
        }
        Some(self.layouts.remove(place).layout)
    }

    /// Whether the panel is in one of them.
    pub(crate) fn contain(&self, panel_id: &str) -> bool {
        self.all()
            .any(|layout| layout.panels().iter().any(|id| *id == panel_id))
    }

    /// Takes a panel out of all of them.
    pub(crate) fn forget(&mut self, panel_id: &str) {
        for named in &mut self.layouts {
            named.layout.retain(&mut |id| id != panel_id);
        }
    }
}

#[cfg(test)]
#[path = "layouts_tests.rs"]
mod layouts_tests;
