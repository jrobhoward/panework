//! A modshell module: a list of notes and an editor. It provides the service `notes.store`.
//!
//! # `notes.store` 1.1
//!
//! Requests and responses are JSON. Since 1.1, the module reports when the result of `list` changes.
//!
//! - `list`: takes nothing. Returns all notes, as `[{ "id": 1, "title": "...", "text": "..." }]`.
//! - `select`: takes the ID of a note. Selects it in the panel and returns `null`. The command
//!   `notes.show` then shows the panel.
//!
//! # Selection
//!
//! The selected note is an item of the kind `notes.note`. Its data is the ID of the note, as JSON. If
//! another module selects such an item, the panel follows. The command `notes.delete` deletes that note.
//!
//! # Drag and drop
//!
//! Text that is dropped on the editor is added to the end of the note, and so is what text files contain.

mod file;
mod store;

use std::mem;
use std::path::Path;

use modshell_sdk::egui::{Button, CentralPanel, Panel, ScrollArea, StrokeKind, TextEdit, Ui};
use modshell_sdk::{
    DropZone, Host, SelectionItem, ServiceError, StateError, UiModule, export_module, kind,
};

use crate::store::Store;

/// The kind of item that a selected note is.
const NOTE: &str = "notes.note";

#[derive(Default)]
struct Notes {
    store: Store,
    /// Whether the editor should take the focus when it is drawn next.
    focus_editor: bool,
    /// The note that the shell was told is selected.
    announced: Option<u64>,
    /// Why the last file could not be added.
    problem: Option<String>,
}

impl UiModule for Notes {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if panel_id != "notes.main" {
            ui.label(format!("The notes module has no panel {panel_id:?}."));
            return;
        }
        Panel::left("list").show(ui, |ui| self.list(ui, host));
        CentralPanel::default().show(ui, |ui| {
            self.editor(ui, host);
            self.drop_zone(ui, host);
        });
        self.announce(host);
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        match command_id {
            "notes.new" => self.add(host),
            "notes.show" => self.focus_editor = true,
            "notes.delete" => self.delete(host),
            _ => {}
        }
        self.announce(host);
    }

    fn service(
        &mut self,
        service: &str,
        method: &str,
        request: &[u8],
        host: &Host,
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
                // The user chose it elsewhere, so it counts even if it was selected here already.
                self.announced = None;
                self.announce(host);
                Ok(b"null".to_vec())
            }
            _ => Err(ServiceError::new(format!("no method {service}/{method}"))),
        }
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        let Some(note) = items.iter().find(|item| item.kind == NOTE) else {
            return;
        };
        let id = serde_json::from_slice(&note.data).ok();
        // Without such a note, none is selected. Otherwise a command could delete another one.
        if !id.is_some_and(|id| self.store.select(id)) {
            self.store.select_none();
        }
        self.announced = self.store.selected();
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
    /// Tells the other modules which note is selected, if they don't know it.
    fn announce(&mut self, host: &Host) {
        let selected = self.store.selected();
        if self.announced == selected {
            return;
        }
        self.announced = selected;
        let item = selected.map(|id| SelectionItem {
            kind: NOTE.to_owned(),
            data: id.to_string().into_bytes(),
        });
        // Can't be too large, and nothing here depends on it.
        let _ = host.set_selection(item.as_slice());
    }

    fn add(&mut self, host: &Host) {
        self.store.add();
        self.focus_editor = true;
        changed(host);
    }

    fn delete(&mut self, host: &Host) {
        self.store.delete_selected();
        changed(host);
    }

    fn list(&mut self, ui: &mut Ui, host: &Host) {
        ui.horizontal(|ui| {
            if ui.button("New").clicked() {
                self.add(host);
            }
            let delete = Button::new("Delete");
            if ui
                .add_enabled(self.store.selected().is_some(), delete)
                .clicked()
            {
                self.delete(host);
            }
        });
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            let mut chosen = None;
            for note in self.store.list() {
                let selected = Some(note.id) == self.store.selected();
                // Two notes can have the same title.
                ui.push_id(note.id, |ui| {
                    if ui.selectable_label(selected, note.title).clicked() {
                        chosen = Some(note.id);
                    }
                });
            }
            if let Some(id) = chosen {
                self.store.select(id);
                // Also if it was selected already: the user may have selected something elsewhere since.
                self.announced = None;
            }
        });
    }

    /// Takes text that the user drags to the editor.
    fn drop_zone(&mut self, ui: &Ui, host: &Host) {
        if self.store.selected().is_none() {
            return;
        }
        let area = ui.max_rect();
        match host.drop_zone(area, &[kind::TEXT, kind::FILE]) {
            DropZone::Hovered => {
                let stroke = ui.visuals().selection.stroke;
                ui.painter()
                    .rect_stroke(area, 2.0, stroke, StrokeKind::Inside);
            }
            DropZone::Dropped(items) => {
                if self.append(&items) {
                    changed(host);
                }
                // The editor was drawn already.
                ui.ctx().request_repaint();
            }
            _ => {}
        }
    }

    /// Adds dropped text to the selected note. Returns whether that changed it.
    fn append(&mut self, items: &[SelectionItem]) -> bool {
        self.problem = None;
        // A note dropped on itself would double its text.
        let selected = self.store.selected().map(|id| id.to_string().into_bytes());
        let mut notes = items.iter().filter(|item| item.kind == NOTE);
        if notes.any(|item| Some(&item.data) == selected.as_ref()) {
            return false;
        }
        let mut texts = Vec::new();
        for item in items {
            let Ok(data) = str::from_utf8(&item.data) else {
                continue;
            };
            if item.kind == kind::TEXT {
                texts.push(data.to_owned());
            } else if item.kind == kind::FILE {
                match file::read_text(Path::new(data)) {
                    Ok(text) => texts.push(text),
                    Err(error) => self.problem = Some(format!("{data} was not added: {error}.")),
                }
            }
        }
        let Some(note) = self.store.selected_text() else {
            return false;
        };
        for text in &texts {
            if !note.is_empty() && !note.ends_with('\n') {
                note.push('\n');
            }
            note.push_str(text);
        }
        !texts.is_empty()
    }

    fn editor(&mut self, ui: &mut Ui, host: &Host) {
        let id = self.store.selected();
        let Some(text) = self.store.selected_text() else {
            ui.weak("No note is selected.");
            return;
        };
        if let Some(problem) = &self.problem {
            ui.label(problem);
        }
        ScrollArea::vertical().show(ui, |ui| {
            let size = ui.available_size();
            // The ID keeps undo and the cursor separate for each note.
            let editor = TextEdit::multiline(text)
                .id_salt(id)
                .hint_text("Type a note")
                .desired_width(f32::INFINITY);
            let editor = ui.add_sized(size, editor);
            if editor.changed() {
                self.problem = None;
                changed(host);
            }
            if mem::take(&mut self.focus_editor) {
                editor.request_focus();
            }
        });
    }
}

/// Tells the users of the service that `list` has another result now.
fn changed(host: &Host) {
    // Fails only if the manifest does not provide the service, and then it has no users.
    let _ = host.service_changed("notes.store");
}

export_module!(Notes);
