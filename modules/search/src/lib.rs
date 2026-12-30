//! A modshell module: a search field and its results. Built with egui 0.35, unlike the shell.
//!
//! It gets the notes from the service `notes.store`. It does not link to the module that provides it.

use std::mem;

use modshell_sdk::egui::{CentralPanel, ScrollArea, TextEdit, Ui};
use modshell_sdk::{CallError, Host, UiModule, export_module};
use serde::Deserialize;

const STORE: &str = "notes.store";

#[derive(Default)]
struct Search {
    query: String,
    /// Whether the search field should take the focus when it is drawn next.
    focus_field: bool,
    /// Why the last result could not be opened.
    error: Option<String>,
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
                self.results(ui, host);
            } else {
                ui.label(format!("The search module has no panel {panel_id:?}."));
            }
        });
    }

    fn command(&mut self, command_id: &str, _host: &Host) {
        self.focus_field |= command_id == "search.open";
    }
}

impl Search {
    fn results(&mut self, ui: &mut Ui, host: &Host) {
        let field = TextEdit::singleline(&mut self.query)
            .hint_text("Search the notes")
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        if mem::take(&mut self.focus_field) {
            field.request_focus();
        }
        // Asked for in each frame, so that the results follow the notes.
        let notes = match list(host) {
            Ok(notes) => notes,
            Err(error) => {
                ui.label(format!("The notes can't be searched: {error}."));
                return;
            }
        };
        let total = notes.len();
        let found = find(notes, &self.query);
        ui.weak(format!("{} of {total} notes", found.len()));
        if let Some(error) = &self.error {
            ui.label(error);
        }
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for note in found {
                // Two notes can have the same title.
                let clicked = ui.push_id(note.id, |ui| ui.selectable_label(false, &note.title));
                if clicked.inner.clicked() {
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

/// The notes that contain every word of the query, in any case.
fn find(mut notes: Vec<Note>, query: &str) -> Vec<Note> {
    let query = query.to_lowercase();
    notes.retain(|note| {
        let text = note.text.to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    });
    notes
}

export_module!(Search);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod lib_tests;
