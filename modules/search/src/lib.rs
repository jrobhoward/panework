//! A modshell module: a search field and its results. Built with egui 0.35, unlike the shell.
//!
//! It gets the notes from the service `notes.store`. It does not link to the module that provides it. Whether upper and
//! lower case letters are different can be set in the shell's window with options.

use std::mem;

use modshell_sdk::egui::{
    Button, CentralPanel, ScrollArea, Sense, TextEdit, TextStyle, TextWrapMode, Ui,
};
use modshell_sdk::{
    CallError, Host, SelectionItem, StandardCommand, StateError, UiModule, export_module, kind,
};
use serde::{Deserialize, Serialize};

const STORE: &str = "notes.store";
/// Version of the saved state. A later one may look different.
const STATE_VERSION: u32 = 1;

#[derive(Default)]
struct Search {
    settings: Settings,
    query: String,
    /// Whether the search field should take the focus when it is drawn next.
    focus_field: bool,
    /// `None` until the notes are needed, and again when they have changed.
    cache: Option<Cache>,
    /// The note that is selected in the notes module.
    selected: Option<u64>,
    /// Why the last result could not be opened.
    error: Option<String>,
}

/// What the user can set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Settings {
    /// Whether upper and lower case letters are different.
    match_case: bool,
}

/// What is saved.
#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    settings: Settings,
}

/// The notes from the last time they were asked for.
struct Cache {
    notes: Vec<Note>,
    /// The query that `found` belongs to.
    query: String,
    /// Indices of the notes that match.
    found: Vec<usize>,
}

/// A note, as `notes.store` returns it.
#[derive(Debug, PartialEq, Eq, Deserialize)]
struct Note {
    id: u64,
    title: String,
    text: String,
}

impl UiModule for Search {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        CentralPanel::default().show(ui, |ui| {
            if panel_id == "search.results" {
                // Without it, only the menu item is missing.
                let _ = host.set_available_commands(panel_id, &[StandardCommand::Find]);
                self.results(ui, host);
            } else if panel_id == "search.settings" {
                self.settings_page(ui);
            } else {
                ui.label(format!("The search module has no panel {panel_id:?}."));
            }
        });
    }

    fn command(&mut self, command_id: &str, _host: &Host) {
        self.focus_field |= command_id == "search.open";
    }

    fn standard_command(&mut self, _panel_id: &str, command: StandardCommand, _host: &Host) {
        self.focus_field |= command == StandardCommand::Find;
    }

    fn service_changed(&mut self, _service: &str, _host: &Host) {
        self.cache = None;
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        let note = items.iter().find(|item| item.kind == "notes.note");
        self.selected = note.and_then(|note| serde_json::from_slice(&note.data).ok());
    }

    fn save_state(&mut self) -> Vec<u8> {
        let state = State {
            version: STATE_VERSION,
            settings: self.settings,
        };
        // Can't fail for these types. An empty result would leave the old state in place.
        serde_json::to_vec(&state).unwrap_or_default()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        let state: State = serde_json::from_slice(state).map_err(StateError::new)?;
        if state.version != STATE_VERSION {
            let reason = format!("it has the unknown version {}", state.version);
            return Err(StateError::new(reason));
        }
        self.settings = state.settings;
        Ok(())
    }
}

impl Search {
    /// A page in the shell's window with options. A change counts at once.
    fn settings_page(&mut self, ui: &mut Ui) {
        let match_case = &mut self.settings.match_case;
        let changed = ui.checkbox(match_case, "Tell upper from lower case");
        if changed.changed() {
            // The panel is drawn again after this.
            self.cache = None;
        }
    }

    fn results(&mut self, ui: &mut Ui, host: &Host) {
        let field = TextEdit::singleline(&mut self.query)
            .hint_text("Search the notes")
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        if mem::take(&mut self.focus_field) {
            field.request_focus();
        }
        let cache = match self.cache.take() {
            Some(cache) => Ok(cache),
            // A failure is not kept, so this tries again in the next frame.
            None => list(host).map(Cache::new),
        };
        let cache = match cache {
            Ok(cache) => self.cache.insert(cache),
            Err(error) => {
                ui.label(format!("The notes can't be searched: {error}."));
                return;
            }
        };
        cache.search(&self.query, self.settings);
        let (total, found) = (cache.notes.len(), cache.found.len());
        ui.weak(format!("{found} of {total} notes"));
        if let Some(error) = &self.error {
            ui.label(error);
        }
        ui.separator();
        // Only the visible rows are drawn, which works because they all have the same height.
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        let padding = 2.0 * ui.spacing().button_padding.y;
        let row = ui.text_style_height(&TextStyle::Button) + padding;
        let row = row.max(ui.spacing().interact_size.y);
        ScrollArea::vertical().show_rows(ui, row, found, |ui, rows| {
            ui.set_min_width(ui.available_width());
            let shown = cache.found.get(rows).unwrap_or_default();
            for note in shown.iter().filter_map(|index| cache.notes.get(*index)) {
                let selected = self.selected == Some(note.id);
                // Two notes can have the same title.
                let row = Button::selectable(selected, &note.title).sense(Sense::click_and_drag());
                let row = ui.push_id(note.id, |ui| ui.add(row)).inner;
                if row.drag_started() {
                    let result = drag(host, note);
                    self.error = result
                        .err()
                        .map(|error| format!("The note can't be dragged: {error}."));
                }
                if row.clicked() {
                    let result = open(host, note.id);
                    self.error = result
                        .err()
                        .map(|error| format!("The note can't be opened: {error}."));
                }
            }
        });
    }
}

fn list(host: &Host) -> Result<Vec<Note>, String> {
    let response = host.call_service(STORE, "list", b"");
    let response = response.map_err(|error| error.to_string())?;
    serde_json::from_slice(&response).map_err(|error| error.to_string())
}

/// Selects a note in the notes module and shows its panel.
fn open(host: &Host, id: u64) -> Result<(), CallError> {
    host.call_service(STORE, "select", id.to_string().as_bytes())?;
    host.run_command("notes.show")
}

/// Lets the user drag a note to another panel, as a note and as text.
fn drag(host: &Host, note: &Note) -> Result<(), CallError> {
    let item = |kind: &str, data: &str| SelectionItem {
        kind: kind.to_owned(),
        data: data.as_bytes().to_vec(),
    };
    let items = [
        item("notes.note", &note.id.to_string()),
        item(kind::TEXT, &note.text),
    ];
    host.start_drag(&note.title, &items)
}

impl Cache {
    fn new(notes: Vec<Note>) -> Self {
        // An empty query finds everything.
        Self {
            found: (0..notes.len()).collect(),
            query: String::new(),
            notes,
        }
    }

    /// Finds the notes again, if the query is another one.
    fn search(&mut self, query: &str, settings: Settings) {
        if self.query != query {
            self.found = find(&self.notes, query, settings);
            query.clone_into(&mut self.query);
        }
    }
}

/// Indices of the notes that contain every word of the query.
fn find(notes: &[Note], query: &str, settings: Settings) -> Vec<usize> {
    let normalize = |text: &str| {
        if settings.match_case {
            text.to_owned()
        } else {
            text.to_lowercase()
        }
    };
    let query = normalize(query);
    let matches = |note: &Note| {
        let text = normalize(&note.text);
        query.split_whitespace().all(|word| text.contains(word))
    };
    let found = notes.iter().enumerate().filter(|(_, note)| matches(note));
    found.map(|(index, _)| index).collect()
}

export_module!(Search);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod lib_tests;
#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
