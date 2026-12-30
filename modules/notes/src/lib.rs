//! A modshell module: a list of notes and an editor. It provides the service `notes.store`.
//!
//! # `notes.store` 1.0
//!
//! Requests and responses are JSON.
//!
//! - `list`: takes nothing. Returns all notes, as `[{ "id": 1, "title": "...", "text": "..." }]`.
//! - `select`: takes the ID of a note. Selects it in the panel and returns `null`. The command
//!   `notes.show` then shows the panel.

mod store;

use std::mem;

use modshell_sdk::egui::{Button, CentralPanel, Panel, ScrollArea, TextEdit, Ui};
use modshell_sdk::{Host, ServiceError, StateError, UiModule, export_module};

use crate::store::Store;

#[derive(Default)]
struct Notes {
    store: Store,
    /// Whether the editor should take the focus when it is drawn next.
    focus_editor: bool,
}

impl UiModule for Notes {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, _host: &Host) {
        if panel_id != "notes.main" {
            ui.label(format!("The notes module has no panel {panel_id:?}."));
            return;
        }
        Panel::left("list").show(ui, |ui| self.list(ui));
        CentralPanel::default().show(ui, |ui| self.editor(ui));
    }

    fn command(&mut self, command_id: &str, _host: &Host) {
        match command_id {
            "notes.new" => self.add(),
            "notes.show" => self.focus_editor = true,
            _ => {}
        }
    }

    fn service(
        &mut self,
        service: &str,
        method: &str,
        request: &[u8],
        _host: &Host,
    ) -> Result<Vec<u8>, ServiceError> {
        match (service, method) {
            ("notes.store", "list") => {
                serde_json::to_vec(&self.store.list()).map_err(ServiceError::new)
            }
            ("notes.store", "select") => {
                let id = serde_json::from_slice(request).map_err(ServiceError::new)?;
                if !self.store.select(id) {
                    return Err(ServiceError::new(format!("there is no note {id}")));
                }
                Ok(b"null".to_vec())
            }
            _ => Err(ServiceError::new(format!("no method {service}/{method}"))),
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.store.save()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        self.store = Store::restore(state).map_err(StateError::new)?;
        Ok(())
    }
}

impl Notes {
    fn add(&mut self) {
        self.store.add();
        self.focus_editor = true;
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("New").clicked() {
                self.add();
            }
            let delete = Button::new("Delete");
            if ui.add_enabled(self.store.can_delete(), delete).clicked() {
                self.store.delete_selected();
            }
        });
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            let mut chosen = None;
            for note in self.store.list() {
                let selected = note.id == self.store.selected();
                // Two notes can have the same title.
                ui.push_id(note.id, |ui| {
                    if ui.selectable_label(selected, note.title).clicked() {
                        chosen = Some(note.id);
                    }
                });
            }
            if let Some(id) = chosen {
                self.store.select(id);
            }
        });
    }

    fn editor(&mut self, ui: &mut Ui) {
        let id = self.store.selected();
        let Some(text) = self.store.selected_text() else {
            return;
        };
        ScrollArea::vertical().show(ui, |ui| {
            let size = ui.available_size();
            // The ID keeps undo and the cursor separate for each note.
            let editor = TextEdit::multiline(text)
                .id_salt(id)
                .hint_text("Type a note")
                .desired_width(f32::INFINITY);
            let editor = ui.add_sized(size, editor);
            if mem::take(&mut self.focus_editor) {
                editor.request_focus();
            }
        });
    }
}

export_module!(Notes);
