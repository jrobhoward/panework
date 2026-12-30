use serde::{Deserialize, Serialize};

/// Version of the saved state. A later one may look different.
const STATE_VERSION: u32 = 1;

/// The notes. There is always at least one, and one of them is selected.
pub(crate) struct Store {
    notes: Vec<Note>,
    /// ID of a note in `notes`.
    selected: u64,
}

#[derive(Serialize, Deserialize)]
struct Note {
    /// Unique, and not used again while the note exists.
    id: u64,
    text: String,
}

/// A note, as the service returns it.
#[derive(Serialize)]
pub(crate) struct Entry<'a> {
    pub(crate) id: u64,
    pub(crate) title: String,
    pub(crate) text: &'a str,
}

#[derive(Serialize, Deserialize)]
struct State<T> {
    version: u32,
    selected: u64,
    notes: T,
}

impl Default for Store {
    fn default() -> Self {
        let text = String::new();
        Self {
            notes: vec![Note { id: 1, text }],
            selected: 1,
        }
    }
}

impl Store {
    pub(crate) fn list(&self) -> Vec<Entry<'_>> {
        let notes = self.notes.iter();
        notes
            .map(|Note { id, text }| Entry {
                id: *id,
                title: title(text),
                text,
            })
            .collect()
    }

    pub(crate) fn selected(&self) -> u64 {
        self.selected
    }

    pub(crate) fn selected_text(&mut self) -> Option<&mut String> {
        let mut notes = self.notes.iter_mut();
        let note = notes.find(|note| note.id == self.selected)?;
        Some(&mut note.text)
    }

    /// Selects a note, if it exists.
    pub(crate) fn select(&mut self, id: u64) -> bool {
        let exists = self.notes.iter().any(|note| note.id == id);
        if exists {
            self.selected = id;
        }
        exists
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
        self.selected = id;
    }

    pub(crate) fn can_delete(&self) -> bool {
        self.notes.len() > 1
    }

    /// Deletes the selected note, unless it is the only one, and selects the one that follows.
    pub(crate) fn delete_selected(&mut self) {
        let index = self.notes.iter().position(|note| note.id == self.selected);
        let Some(index) = index.filter(|_| self.can_delete()) else {
            return;
        };
        self.notes.remove(index);
        let next = self.notes.get(index).or(self.notes.last());
        if let Some(note) = next {
            self.selected = note.id;
        }
    }

    pub(crate) fn save(&self) -> Vec<u8> {
        let state = State {
            version: STATE_VERSION,
            selected: self.selected,
            notes: &self.notes,
        };
        // Can't fail for these types. An empty result would leave the old state in place.
        serde_json::to_vec(&state).unwrap_or_default()
    }

    pub(crate) fn restore(state: &[u8]) -> Result<Self, String> {
        let state: State<Vec<Note>> =
            serde_json::from_slice(state).map_err(|error| error.to_string())?;
        if state.version != STATE_VERSION {
            return Err(format!("it has the unknown version {}", state.version));
        }
        let mut ids: Vec<u64> = state.notes.iter().map(|note| note.id).collect();
        ids.sort_unstable();
        ids.dedup();
        let Some(&first) = ids.first() else {
            return Err("it has no notes".to_owned());
        };
        if ids.len() != state.notes.len() {
            return Err("two notes have the same ID".to_owned());
        }
        let is_there = ids.contains(&state.selected);
        Ok(Self {
            notes: state.notes,
            selected: if is_there { state.selected } else { first },
        })
    }
}

/// The first line, shortened.
fn title(note: &str) -> String {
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
