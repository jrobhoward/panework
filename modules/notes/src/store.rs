use std::collections::BTreeMap;

use notes_data::NoteList;
use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use crate::tabs::Tabs;

/// Version of the saved state. A later one may look different.
const STATE_VERSION: u32 = 1;

/// The notes. There can be none.
pub(crate) struct Store {
    notes: Vec<Note>,
    /// ID of a note in `notes`.
    selected: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Note {
    /// Unique, and not used again while the note exists.
    id: u64,
    text: String,
}

#[derive(Serialize, Deserialize)]
struct State<T, S> {
    version: u32,
    selected: Option<u64>,
    notes: T,
    /// Which note is open in which panel. Older states have none.
    #[serde(default)]
    tabs: BTreeMap<String, u64>,
    /// Older states have none.
    #[serde(default)]
    settings: S,
}

impl Default for Store {
    fn default() -> Self {
        let text = String::new();
        Self {
            notes: vec![Note { id: 1, text }],
            selected: Some(1),
        }
    }
}

impl Store {
    /// The IDs and titles of all notes.
    pub(crate) fn titles(&self) -> impl Iterator<Item = (u64, String)> {
        let notes = self.notes.iter();
        notes.map(|note| (note.id, title(&note.text)))
    }

    /// All notes, as the service returns them.
    pub(crate) fn list(&self) -> NoteList {
        let notes = self.notes.iter();
        let notes = notes.map(|Note { id, text }| notes_data::Note {
            id: *id,
            title: title(text),
            text: text.clone(),
        });
        NoteList {
            notes: notes.collect(),
        }
    }

    pub(crate) fn selected(&self) -> Option<u64> {
        self.selected
    }

    pub(crate) fn text(&self, id: u64) -> Option<&str> {
        let note = self.notes.iter().find(|note| note.id == id);
        Some(&note?.text)
    }

    /// The title that `list` shows for a note.
    pub(crate) fn title(&self, id: u64) -> Option<String> {
        self.text(id).map(title)
    }

    /// Replaces the text of a note, if it exists.
    pub(crate) fn set_text(&mut self, id: u64, text: String) {
        if let Some(note) = self.notes.iter_mut().find(|note| note.id == id) {
            note.text = text;
        }
    }

    pub(crate) fn selected_text(&mut self) -> Option<&mut String> {
        let mut notes = self.notes.iter_mut();
        let note = notes.find(|note| Some(note.id) == self.selected)?;
        Some(&mut note.text)
    }

    /// Selects a note, if it exists.
    pub(crate) fn select(&mut self, id: u64) -> bool {
        let exists = self.notes.iter().any(|note| note.id == id);
        if exists {
            self.selected = Some(id);
        }
        exists
    }

    pub(crate) fn select_none(&mut self) {
        self.selected = None;
    }

    /// Adds an empty note and selects it.
    pub(crate) fn add(&mut self) {
        // The first number that is free, so that no saved ID can make this overflow.
        let is_free = |id: &u64| self.notes.iter().all(|note| note.id != *id);
        let Some(id) = (1..=u64::MAX).find(is_free) else {
            return;
        };
        let text = String::new();
        self.notes.push(Note { id, text });
        self.selected = Some(id);
    }

    /// Deletes the selected note, if there is one, and selects the one that follows.
    pub(crate) fn delete_selected(&mut self) {
        let mut notes = self.notes.iter();
        let Some(index) = notes.position(|note| Some(note.id) == self.selected) else {
            return;
        };
        self.notes.remove(index);
        let next = self.notes.get(index).or(self.notes.last());
        self.selected = next.map(|note| note.id);
    }

    pub(crate) fn save(&self, tabs: &Tabs, settings: &Settings) -> Vec<u8> {
        let state = State {
            version: STATE_VERSION,
            selected: self.selected,
            notes: &self.notes,
            tabs: tabs.notes(),
            settings,
        };
        // Can't fail for these types. An empty result would leave the old state in place.
        serde_json::to_vec(&state).unwrap_or_default()
    }

    pub(crate) fn restore(state: &[u8]) -> Result<(Self, Tabs, Settings), String> {
        let state: State<Vec<Note>, Settings> =
            serde_json::from_slice(state).map_err(|error| error.to_string())?;
        if state.version != STATE_VERSION {
            return Err(format!("it has the unknown version {}", state.version));
        }
        let mut ids: Vec<u64> = state.notes.iter().map(|note| note.id).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != state.notes.len() {
            return Err("two notes have the same ID".to_owned());
        }
        let selected = state.selected.filter(|id| ids.contains(id));
        let store = Self {
            notes: state.notes,
            selected: selected.or(ids.first().copied()),
        };
        let tabs = Tabs::restore(state.tabs, &store);
        Ok((store, tabs, state.settings.checked()))
    }
}

/// The first line, shortened.
pub(crate) fn title(note: &str) -> String {
    const MAX_CHARS: usize = 24;
    let line = note.lines().next().unwrap_or_default().trim();
    if line.is_empty() {
        return "Empty note".to_owned();
    }
    let mut title: String = line.chars().take(MAX_CHARS).collect();
    if line.chars().nth(MAX_CHARS).is_some() {
        title.push('…');
    }
    title
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod store_tests;
