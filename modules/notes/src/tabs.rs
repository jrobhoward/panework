use std::collections::BTreeMap;

use crate::store::{Store, title};

/// The notes that are open in tabs of their own, by the ID of the panel.
///
/// Changes in such a tab are kept as a draft until they are saved. The rest of the module sees the note as it
/// was before.
#[derive(Default)]
pub(crate) struct Tabs(BTreeMap<String, Tab>);

struct Tab {
    note: u64,
    draft: Option<Draft>,
}

struct Draft {
    text: String,
    /// The note as it was before the first change.
    base: String,
}

impl Tab {
    fn text<'a>(&'a self, store: &'a Store) -> Option<&'a str> {
        let saved = store.text(self.note)?;
        Some(self.draft.as_ref().map_or(saved, |draft| &draft.text))
    }
}

impl Tabs {
    pub(crate) fn open(&mut self, panel_id: String, note: u64) {
        self.0.insert(panel_id, Tab { note, draft: None });
    }

    pub(crate) fn close(&mut self, panel_id: &str) {
        self.0.remove(panel_id);
    }

    /// The panel in which a note is open.
    pub(crate) fn find(&self, note: u64) -> Option<&str> {
        let mut tabs = self.0.iter();
        tabs.find_map(|(panel_id, tab)| (tab.note == note).then_some(panel_id.as_str()))
    }

    /// Forgets the tabs of notes that are gone. A new note could get the same ID.
    pub(crate) fn retain(&mut self, store: &Store) {
        self.0.retain(|_, tab| store.text(tab.note).is_some());
    }

    /// The text to show, with changes that are not saved. `None` if the note is gone.
    pub(crate) fn text(&self, panel_id: &str, store: &Store) -> Option<String> {
        self.0.get(panel_id)?.text(store).map(str::to_owned)
    }

    /// Takes over what the user has written.
    pub(crate) fn edit(&mut self, panel_id: &str, text: String, store: &Store) {
        let Some(tab) = self.0.get_mut(panel_id) else {
            return;
        };
        let Some(saved) = store.text(tab.note) else {
            return;
        };
        if text == saved {
            // Undone, or written elsewhere too.
            tab.draft = None;
            return;
        }
        let draft = tab.draft.get_or_insert_with(|| Draft {
            text: String::new(),
            base: saved.to_owned(),
        });
        draft.text = text;
    }

    pub(crate) fn is_modified(&self, panel_id: &str) -> bool {
        let tab = self.0.get(panel_id);
        tab.is_some_and(|tab| tab.draft.is_some())
    }

    /// Whether the note was changed elsewhere since the draft was begun. Saving replaces that.
    pub(crate) fn has_conflict(&self, panel_id: &str, store: &Store) -> bool {
        let tab = self.0.get(panel_id);
        let draft = tab.and_then(|tab| Some((tab.note, tab.draft.as_ref()?)));
        draft.is_some_and(|(note, draft)| store.text(note) != Some(&draft.base))
    }

    /// Writes the draft into the note. Returns whether there was one.
    pub(crate) fn save(&mut self, panel_id: &str, store: &mut Store) -> bool {
        let Some(tab) = self.0.get_mut(panel_id) else {
            return false;
        };
        let Some(draft) = tab.draft.take() else {
            return false;
        };
        store.set_text(tab.note, draft.text);
        true
    }

    /// The panels, and the title of each.
    pub(crate) fn titles(&self, store: &Store) -> Vec<(String, String)> {
        let tabs = self.0.iter();
        tabs.filter_map(|(panel_id, tab)| Some((panel_id.clone(), title(tab.text(store)?))))
            .collect()
    }

    /// Which note is open in which panel, for the saved state. Drafts are left out, since the user can still
    /// decide not to save them.
    pub(crate) fn notes(&self) -> BTreeMap<String, u64> {
        let tabs = self.0.iter();
        tabs.map(|(panel_id, tab)| (panel_id.clone(), tab.note))
            .collect()
    }

    pub(crate) fn restore(notes: BTreeMap<String, u64>, store: &Store) -> Self {
        let tabs = notes.into_iter();
        let tabs = tabs.map(|(panel_id, note)| (panel_id, Tab { note, draft: None }));
        let mut tabs = Self(tabs.collect());
        tabs.retain(store);
        tabs
    }
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tabs_tests;
