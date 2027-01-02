//! A panework module: a list of notes and an editor. It provides the service `notes.store`.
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
//! another module selects such an item, the panel follows. The command `notes.delete` deletes that note. A right click
//! on a note opens the menu with the commands that all modules have for it.
//!
//! # Tabs
//!
//! The command `notes.open`, or a double click, opens the selected note in a tab of its own: a copy of the panel
//! `notes.note`. Changes in there count only once they are saved.
//!
//! # Text files
//!
//! The command `notes.save-as` saves the selected note as a text file. The user chooses the place in the system's
//! dialog. The file gets the text that the note has at that time, without changes in a tab that are not saved.
//!
//! # Settings
//!
//! The module has a page in the shell's window with options, for the size of the text in notes.
//!
//! # Drag and drop
//!
//! Text that is dropped on the editor of the panel `notes.main` is added to the end of the note, and so is what text files contain.

mod file;
mod settings;
mod store;
mod tabs;

use std::fs;
use std::path::{Path, PathBuf};

use panework::egui::{Button, CentralPanel, Id, Panel, ScrollArea, StrokeKind, TextEdit, Ui};
use panework::{
    Answer, DropZone, Host, RequestId, SaveError, SelectionItem, ServiceError, StandardCommand,
    StateError, UiModule, commands, export_module, kind,
};

use crate::settings::Settings;
use crate::store::Store;
use crate::tabs::Tabs;

/// The panel that lists all notes.
const MAIN: &str = "notes.main";
/// The page in the shell's window with options.
const SETTINGS: &str = "notes.settings";
/// The kind of item that a selected note is.
const NOTE: &str = "notes.note";

#[derive(Default)]
struct Notes {
    store: Store,
    tabs: Tabs,
    settings: Settings,
    /// The panel whose editor should take the focus when it is drawn next.
    focus_editor: Option<String>,
    /// The note that the shell was told is selected.
    announced: Option<u64>,
    /// Why the last file could not be added.
    problem: Option<String>,
    /// The notes for which the user is choosing a file.
    saving: Vec<(RequestId<Option<PathBuf>>, u64)>,
    /// What the editors have to undo or redo when they are drawn next, by panel.
    undo: Vec<(String, StandardCommand)>,
}

impl UiModule for Notes {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if panel_id == MAIN {
            Panel::left("list").show(ui, |ui| self.list(ui, host));
            CentralPanel::default().show(ui, |ui| {
                self.editor(panel_id, ui, host);
                self.drop_zone(ui, host);
            });
        } else if panel_id == SETTINGS {
            CentralPanel::default().show(ui, |ui| self.settings.page(ui));
        } else {
            CentralPanel::default().show(ui, |ui| self.tab(panel_id, ui, host));
        }
        self.announce(host);
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        match command_id {
            "notes.new" => self.add(host),
            "notes.show" => self.focus_editor = Some(MAIN.to_owned()),
            "notes.delete" => self.delete(host),
            "notes.open" => self.open(host),
            "notes.save-as" => self.ask_for_file(host),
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

    fn answered(&mut self, answer: Answer, host: &Host) {
        let mut saving = self.saving.iter().enumerate();
        let found = saving.find_map(|(place, (id, _))| Some((place, answer.to(*id)?)));
        // Otherwise it is the answer to a message, which means nothing.
        let Some((place, chosen)) = found else {
            return;
        };
        let (_, note) = self.saving.remove(place);
        let saved = match chosen {
            Ok(None) => return,
            Ok(Some(path)) => self.save_as(note, &path),
            Err(error) => Err(format!("{error}.")),
        };
        match saved {
            Ok(message) => {
                // Without that, everything is saved all the same.
                let _ = host.set_status(&message);
            }
            Err(reason) => self.tell("The note was not saved", &reason, host),
        }
    }

    fn save_panel(&mut self, panel_id: &str, host: &Host) -> Result<(), SaveError> {
        self.save_tab(panel_id, host);
        self.announce(host);
        Ok(())
    }

    fn standard_command(&mut self, panel_id: &str, command: StandardCommand, _host: &Host) {
        self.undo.push((panel_id.to_owned(), command));
    }

    fn panel_closed(&mut self, panel_id: &str, _host: &Host) {
        self.undo.retain(|(id, _)| id != panel_id);
        self.tabs.close(panel_id);
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.store.save(&self.tabs, &self.settings)
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        let restored = Store::restore(state).map_err(StateError::new)?;
        (self.store, self.tabs, self.settings) = restored;
        Ok(())
    }
}

impl Notes {
    /// Tells the shell what the tabs are called, and the other modules which note is selected if they don't
    /// know it.
    fn announce(&mut self, host: &Host) {
        for (panel_id, title) in self.tabs.titles(&self.store) {
            // Fails only if the shell has closed the panel, and then it has no title.
            let _ = host.set_panel(&panel_id, &title, self.tabs.is_modified(&panel_id));
        }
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
        self.focus_editor = Some(MAIN.to_owned());
        changed(host);
    }

    fn delete(&mut self, host: &Host) {
        for (panel_id, _) in self.tabs.titles(&self.store) {
            // The tab of the deleted note says that it is gone, and has nothing left to save.
            let _ = host.set_panel(&panel_id, "", false);
        }
        self.store.delete_selected();
        self.tabs.retain(&self.store);
        changed(host);
    }

    /// Opens the selected note in a tab of its own, or shows the one that it has.
    fn open(&mut self, host: &Host) {
        let Some(note) = self.store.selected() else {
            return;
        };
        if let Some(panel_id) = self.tabs.find(note).map(str::to_owned) {
            if host.show_panel(&panel_id).is_ok() {
                self.focus_editor = Some(panel_id);
                return;
            }
            // The shell has lost its layout, and the tab with it.
            self.tabs.close(&panel_id);
        }
        match host.open_panel("notes.note") {
            Ok(panel_id) => {
                self.focus_editor = Some(panel_id.clone());
                self.tabs.open(panel_id, note);
            }
            Err(error) => {
                self.problem = Some(format!("The note was not opened in a tab: {error}."));
            }
        }
    }

    /// Lets the user choose where to save the selected note.
    fn ask_for_file(&mut self, host: &Host) {
        let Some(note) = self.store.selected() else {
            return;
        };
        let title = self.store.title(note).unwrap_or_default();
        let name = format!("{}.txt", title.trim_end_matches('…'));
        match host.save_file("Save note as text file", &name, &[("Text", &["txt"])]) {
            Ok(id) => {
                self.saving.push((id, note));
            }
            Err(error) => self.tell("The note can't be saved", &format!("{error}."), host),
        }
    }

    /// Writes a note to a file. The shell waits meanwhile, which is short for a text. Both results are for the user.
    fn save_as(&self, note: u64, path: &Path) -> Result<String, String> {
        let text = self.store.text(note);
        let text = text.ok_or("It was deleted while you were choosing a file.")?;
        let path_text = path.display();
        fs::write(path, text).map_err(|error| format!("{path_text}: {error}."))?;
        Ok(format!("The note was saved as {path_text}"))
    }

    /// Shows the user a message.
    fn tell(&mut self, title: &str, message: &str, host: &Host) {
        if let Err(error) = host.ask(title, message, &["OK"]) {
            self.problem = Some(format!("{title}. {message} ({error})"));
        }
    }

    fn save_tab(&mut self, panel_id: &str, host: &Host) {
        if self.tabs.save(panel_id, &mut self.store) {
            changed(host);
        }
    }

    /// Undoes or redoes changes in an editor, if the user wanted that. Call it before the editor is added.
    fn undo(&mut self, panel_id: &str, ui: &Ui, editor: Id) {
        for (_, command) in self.undo.extract_if(.., |(id, _)| id == panel_id) {
            commands::undo_in_text_field(ui, editor, command);
        }
    }

    /// A note in a tab of its own.
    fn tab(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        ui.horizontal(|ui| {
            let save = Button::new("Save");
            let is_modified = self.tabs.is_modified(panel_id);
            if ui.add_enabled(is_modified, save).clicked() {
                self.save_tab(panel_id, host);
            }
            if self.tabs.has_conflict(panel_id, &self.store) {
                ui.label("This note was changed elsewhere. Saving replaces that.");
            }
        });
        let text = self.tabs.text(panel_id, &self.store);
        offer_undo(panel_id, text.is_some(), host);
        let Some(mut text) = text else {
            ui.weak("This note was deleted.");
            return;
        };
        let id = ui.make_persistent_id("editor");
        self.undo(panel_id, ui, id);
        ScrollArea::vertical().show(ui, |ui| {
            let size = ui.available_size();
            let editor = TextEdit::multiline(&mut text)
                .id(id)
                .font(self.settings.font())
                .hint_text("Type a note")
                .desired_width(f32::INFINITY);
            let editor = ui.add_sized(size, editor);
            if editor.changed() {
                self.tabs.edit(panel_id, text, &self.store);
            }
            if self.focus_editor.take_if(|id| id == panel_id).is_some() {
                editor.request_focus();
            }
        });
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
            let mut open = false;
            let mut wants_menu = false;
            for note in self.store.list() {
                let selected = Some(note.id) == self.store.selected();
                // Two notes can have the same title.
                ui.push_id(note.id, |ui| {
                    let label = ui.selectable_label(selected, note.title);
                    if label.clicked() || label.secondary_clicked() {
                        chosen = Some(note.id);
                        open = label.double_clicked();
                        wants_menu = label.secondary_clicked();
                    }
                });
            }
            if let Some(id) = chosen {
                self.store.select(id);
                // Also if it was selected already: the user may have selected something elsewhere since.
                self.announced = None;
                if open {
                    self.open(host);
                }
                if wants_menu {
                    // The menu is for what the shell knows to be selected.
                    self.announce(host);
                    let shown = host.show_context_menu();
                    self.problem = shown
                        .err()
                        .map(|error| format!("There is no menu: {error}."));
                }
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

    fn editor(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        let note = self.store.selected();
        offer_undo(panel_id, note.is_some(), host);
        // Keeps undo and the cursor separate for each note.
        let id = ui.make_persistent_id(("editor", note));
        self.undo(panel_id, ui, id);
        let font = self.settings.font();
        let Some(text) = self.store.selected_text() else {
            ui.weak("No note is selected.");
            return;
        };
        if let Some(problem) = &self.problem {
            ui.label(problem);
        }
        ScrollArea::vertical().show(ui, |ui| {
            let size = ui.available_size();
            let editor = TextEdit::multiline(text)
                .id(id)
                .font(font)
                .hint_text("Type a note")
                .desired_width(f32::INFINITY);
            let editor = ui.add_sized(size, editor);
            if editor.changed() {
                self.problem = None;
                changed(host);
            }
            if self.focus_editor.take_if(|id| id == panel_id).is_some() {
                editor.request_focus();
            }
        });
    }
}

/// Has the shell offer Undo and Redo for a panel with an editor. Whether there is something to undo is not known here:
/// egui only tells after a copy of all texts from before.
fn offer_undo(panel_id: &str, has_editor: bool, host: &Host) {
    let commands: &[StandardCommand] = if has_editor {
        &[StandardCommand::Undo, StandardCommand::Redo]
    } else {
        &[]
    };
    // Without the menu items, the keys work all the same.
    let _ = host.set_available_commands(panel_id, commands);
}

/// Tells the users of the service that `list` has another result now.
fn changed(host: &Host) {
    // Fails only if the manifest does not provide the service, and then it has no users.
    let _ = host.service_changed("notes.store");
}

export_module!(Notes);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
