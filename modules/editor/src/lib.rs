//! A panework module: an editor for text files in UTF-8.
//!
//! Each file has a tab of its own, a copy of the panel `editor.text`. The module opens files of all kinds, unless there is
//! another module for a kind. Changes count once they are saved. The shell asks about them before it closes a tab.
//!
//! `File/New/Text file` opens an empty text. The user chooses a place for it when it is saved.

mod buffer;
mod columns;
mod document;
mod file;
mod find;
mod keys;
mod search;
mod settings;
mod syntax;
mod text;
mod view;
mod vim;
mod watch;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use panework::egui::{CentralPanel, Frame, Ui};
use panework::{
    Answer, CallError, Host, OpenError, RequestId, SaveError, StandardCommand, StateError,
    UiModule, export_module,
};
use serde::{Deserialize, Serialize};

use crate::buffer::Pos;
use crate::document::Document;
use crate::settings::Settings;
use crate::vim::{Register, Wish};
use crate::watch::{Files, Watch};

/// The panel, which has a copy for each text.
const PANEL: &str = "editor.text";
/// The page in the options.
const SETTINGS: &str = "editor.settings";
/// Name of a text that was never saved.
const UNTITLED: &str = "New text";

#[derive(Debug, Default)]
struct Editor {
    /// By the ID of the panel.
    documents: BTreeMap<String, Document>,
    settings: Settings,
    /// What the keys of Vim have deleted or copied last. It is the same for all texts.
    register: Register,
    /// What the shell was told of each panel: the title, whether it is modified, and what it can do.
    told: HashMap<String, (String, bool, Vec<StandardCommand>)>,
    /// The panels for which the user is choosing a file.
    saving: Vec<(RequestId<Option<PathBuf>>, String)>,
    /// The panels for which the user is asked whether to replace what another program wrote.
    replacing: Vec<(RequestId<Option<usize>>, String)>,
    /// The panels to close once they are saved.
    closing: BTreeSet<String>,
    /// Looks at the files, once there are some.
    watch: Option<Watch>,
    /// What it was told last.
    watched: Files,
}

/// What is kept until the shell runs again. Texts that were never saved are left out.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    open: BTreeMap<String, OpenFile>,
    settings: Settings,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenFile {
    path: PathBuf,
    /// Line and byte of the cursor, from 0.
    cursor: (usize, usize),
}

impl UiModule for Editor {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if panel_id == SETTINGS {
            CentralPanel::default().show(ui, |ui| self.settings.page(ui));
            return;
        }
        // A new text was open when the program ended, and its panel is there again.
        let (settings, register) = (&self.settings, &mut self.register);
        let document = self.documents.entry(panel_id.to_owned());
        let document = document.or_insert_with(|| Document::empty(settings.indent()));
        let frame = Frame::central_panel(ui.style()).inner_margin(0);
        CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| document.show(ui, settings, register));
        host.take_keys(document.shortcuts());
        let wish = document.take_wish();
        self.announce(host);
        if let Some(wish) = wish {
            self.grant(panel_id, &wish, host);
        }
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        if command_id == "editor.new" {
            let opened = self.add(Document::empty(self.settings.indent()), host);
            if let Err(error) = opened {
                tell("There is no new text", &format!("{error}."), host);
            }
        }
        self.announce(host);
    }

    fn open_file(&mut self, path: &Path, host: &Host) -> Result<(), OpenError> {
        if let Some(panel_id) = self.find(path) {
            if host.show_panel(&panel_id).is_ok() {
                if let Some(document) = self.documents.get_mut(&panel_id) {
                    document.focus();
                }
                return Ok(());
            }
            // The shell has lost its layout, and the tab with it.
            self.documents.remove(&panel_id);
        }
        let document = Document::read(path, self.settings.indent()).map_err(OpenError::new)?;
        self.add(document, host)
            .map_err(|error| OpenError::new(error.to_string()))?;
        self.announce(host);
        Ok(())
    }

    fn answered(&mut self, answer: Answer, host: &Host) {
        let mut replacing = self.replacing.iter().enumerate();
        let found = replacing.find_map(|(place, (id, _))| Some((place, answer.to(*id)?)));
        if let Some((place, button)) = found {
            let (_, panel_id) = self.replacing.remove(place);
            let path = self.documents.get(&panel_id).and_then(Document::path);
            if let (Ok(Some(0)), Some(path)) = (button, path.map(Path::to_owned)) {
                self.save_or_tell(&panel_id, &path, host);
            }
            self.announce(host);
            return self.close_saved(&panel_id, host);
        }
        let mut saving = self.saving.iter().enumerate();
        let found = saving.find_map(|(place, (id, _))| Some((place, answer.to(*id)?)));
        // Otherwise it is the answer to a message, which means nothing.
        let Some((place, chosen)) = found else {
            return;
        };
        let (_, panel_id) = self.saving.remove(place);
        match chosen {
            Ok(None) => {}
            Ok(Some(path)) => self.save_or_tell(&panel_id, &path, host),
            Err(error) => tell("The text was not saved", &format!("{error}."), host),
        }
        self.announce(host);
        self.close_saved(&panel_id, host);
    }

    /// Another program has changed a file.
    fn woken(&mut self, host: &Host) {
        for document in self.documents.values_mut() {
            if document.look()
                && let Some(path) = document.path()
            {
                // Without that, the new text is there all the same.
                let _ = host.set_status(&format!(
                    "{} has changed, and was read again",
                    path.display()
                ));
            }
        }
        self.announce(host);
    }

    fn save_panel(&mut self, panel_id: &str, host: &Host) -> Result<(), SaveError> {
        let document = self.documents.get(panel_id);
        let has_conflict = document.is_some_and(Document::has_conflict);
        let path = document.and_then(Document::path).map(Path::to_owned);
        let refused = |error: CallError| SaveError::new(error.to_string());
        let saved = match path {
            Some(path) if has_conflict => {
                self.ask_to_replace(panel_id, &path, host).map_err(refused)
            }
            Some(path) => self.save(panel_id, &path, host).map_err(SaveError::new),
            None => self.choose_place(panel_id, host).map_err(refused),
        };
        self.announce(host);
        saved
    }

    fn standard_command(&mut self, panel_id: &str, command: StandardCommand, host: &Host) {
        let Some(document) = self.documents.get_mut(panel_id) else {
            return;
        };
        match command {
            StandardCommand::Undo => document.edit(|text| _ = text.undo()),
            StandardCommand::Redo => document.edit(|text| _ = text.redo()),
            StandardCommand::Find => document.find(),
            StandardCommand::SaveAs => {
                if let Err(error) = self.choose_place(panel_id, host) {
                    tell("The text can't be saved", &format!("{error}."), host);
                }
            }
        }
        self.announce(host);
    }

    fn panel_closed(&mut self, panel_id: &str, _host: &Host) {
        self.documents.remove(panel_id);
        self.told.remove(panel_id);
        self.saving.retain(|(_, id)| id != panel_id);
        self.replacing.retain(|(_, id)| id != panel_id);
        self.closing.remove(panel_id);
    }

    fn save_state(&mut self) -> Vec<u8> {
        let open = self.documents.iter().filter_map(|(panel_id, document)| {
            let Pos { line, byte } = document.cursor();
            let file = OpenFile {
                path: document.path()?.to_owned(),
                cursor: (line, byte),
            };
            Some((panel_id.clone(), file))
        });
        let state = State {
            open: open.collect(),
            settings: self.settings.clone(),
        };
        // Fails only for a path that is not Unicode, and the shell opens none of those.
        serde_json::to_vec(&state).unwrap_or_default()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        let state: State = serde_json::from_slice(state).map_err(StateError::new)?;
        let open = state.open.into_iter();
        let documents = open.map(|(panel_id, OpenFile { path, cursor })| {
            let cursor = Pos::new(cursor.0, cursor.1);
            (panel_id, Document::restored(path, cursor))
        });
        self.documents = documents.collect();
        self.settings = state.settings.checked();
        Ok(())
    }
}

impl Editor {
    /// Shows a text in a tab of its own.
    fn add(&mut self, mut document: Document, host: &Host) -> Result<(), CallError> {
        let panel_id = host.open_panel(PANEL)?;
        document.focus();
        self.told.remove(&panel_id);
        self.documents.insert(panel_id, document);
        Ok(())
    }

    /// The panel in which a file is open.
    fn find(&self, path: &Path) -> Option<String> {
        // There can be several ways to one file.
        let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let wanted = real(path);
        let mut documents = self.documents.iter();
        let found =
            documents.find(|(_, document)| document.path().map(real) == Some(wanted.clone()));
        found.map(|(panel_id, _)| panel_id.clone())
    }

    /// Does what the keys want for a whole text.
    fn grant(&mut self, panel_id: &str, wish: &Wish, host: &Host) {
        match wish {
            Wish::Save | Wish::SaveAndClose => {
                if *wish == Wish::SaveAndClose {
                    self.closing.insert(panel_id.to_owned());
                }
                if let Err(error) = self.save_panel(panel_id, host) {
                    self.closing.remove(panel_id);
                    tell("The text was not saved", &format!("{error}."), host);
                }
                self.close_saved(panel_id, host);
            }
            Wish::Discard => {
                if let Some(document) = self.documents.get_mut(panel_id) {
                    document.discard(self.settings.indent());
                }
                // So that the shell does not ask about the changes.
                self.announce(host);
                close(panel_id, host);
            }
            // The shell asks if there are changes.
            Wish::Close => close(panel_id, host),
            // The view has done that.
            Wish::Copy(_) => {}
        }
    }

    /// Closes a panel that was to be saved first, unless the user is still asked about that.
    fn close_saved(&mut self, panel_id: &str, host: &Host) {
        let is_asked = self.saving.iter().any(|(_, id)| id == panel_id)
            || self.replacing.iter().any(|(_, id)| id == panel_id);
        if is_asked || !self.closing.remove(panel_id) {
            return;
        }
        let document = self.documents.get(panel_id);
        // The user can have cancelled it.
        if document.is_some_and(|document| document.path().is_some() && !document.is_modified()) {
            close(panel_id, host);
        }
    }

    /// Writes a text into a file. The error is for the user.
    fn save(&mut self, panel_id: &str, path: &Path, host: &Host) -> Result<(), String> {
        let Some(document) = self.documents.get_mut(panel_id) else {
            return Ok(());
        };
        document.save(path)?;
        // Without that, the text is saved all the same.
        let _ = host.set_status(&format!("Saved {}", path.display()));
        Ok(())
    }

    /// The same when no one waits for the result.
    fn save_or_tell(&mut self, panel_id: &str, path: &Path, host: &Host) {
        if let Err(reason) = self.save(panel_id, path, host) {
            let message = format!("{}: {reason}.", path.display());
            tell("The text was not saved", &message, host);
        }
    }

    /// Asks whether to save a text although another program has changed its file.
    fn ask_to_replace(
        &mut self,
        panel_id: &str,
        path: &Path,
        host: &Host,
    ) -> Result<(), CallError> {
        if self.replacing.iter().any(|(_, id)| id == panel_id) {
            return Ok(());
        }
        let message = format!(
            "Another program has changed {} since it was opened. Saving replaces that.",
            path.display()
        );
        let id = host.ask("Replace the file?", &message, &["Replace", "Cancel"])?;
        self.replacing.push((id, panel_id.to_owned()));
        Ok(())
    }

    /// Lets the user choose a file to save a text in.
    fn choose_place(&mut self, panel_id: &str, host: &Host) -> Result<(), CallError> {
        // The dialog is open already.
        if self.saving.iter().any(|(_, id)| id == panel_id) {
            return Ok(());
        }
        let path = self.documents.get(panel_id).and_then(Document::path);
        let name = path.and_then(Path::file_name);
        let name = name.map_or_else(
            || format!("{UNTITLED}.txt"),
            |name| name.to_string_lossy().into_owned(),
        );
        let id = host.save_file("Save as", &name, &[])?;
        self.saving.push((id, panel_id.to_owned()));
        Ok(())
    }

    /// What the tabs are called. If several files have the same name, their directories are named too.
    fn titles(&self) -> Vec<(String, String)> {
        fn part(path: Option<&Path>) -> String {
            let name = path.and_then(Path::file_name);
            name.unwrap_or_default().to_string_lossy().into_owned()
        }
        let named = self.documents.iter().map(|(panel_id, document)| {
            let path = document.path();
            let name = path.map_or(UNTITLED.to_owned(), |_| part(path));
            (panel_id, name, part(path.and_then(Path::parent)))
        });
        let named: Vec<(&String, String, String)> = named.collect();
        let mut seen = BTreeSet::new();
        let several: BTreeSet<&str> = named
            .iter()
            .filter_map(|(_, name, _)| (!seen.insert(name.as_str())).then_some(name.as_str()))
            .collect();
        let titles = named.iter().map(|(panel_id, name, parent)| {
            let title = if several.contains(name.as_str()) && !parent.is_empty() {
                format!("{name} ({parent})")
            } else {
                name.clone()
            };
            ((*panel_id).clone(), title)
        });
        titles.collect()
    }

    /// Tells the shell what the tabs are called, which ones have changes, and what they can do. Also sees to it that the
    /// right files are watched.
    fn announce(&mut self, host: &Host) {
        let watched = self.documents.values().filter_map(Document::watched);
        let watched: Files = watched.collect();
        if watched != self.watched {
            let waker = host.waker();
            let watch = self
                .watch
                .get_or_insert_with(|| Watch::new(move || waker.wake()));
            watch.set_files(watched.clone());
            self.watched = watched;
        }
        for (panel_id, title) in self.titles() {
            let Some(document) = self.documents.get(&panel_id) else {
                continue;
            };
            let mut commands = Vec::new();
            if let Some(text) = document.text() {
                commands.extend([StandardCommand::SaveAs, StandardCommand::Find]);
                let buffer = text.buffer();
                if buffer.can_undo() {
                    commands.push(StandardCommand::Undo);
                }
                if buffer.can_redo() {
                    commands.push(StandardCommand::Redo);
                }
            }
            let state = (title, document.is_modified(), commands);
            if self.told.get(&panel_id) == Some(&state) {
                continue;
            }
            // Both fail only if the shell has closed the panel, and then it needs neither.
            let _ = host.set_panel(&panel_id, &state.0, state.1);
            let _ = host.set_available_commands(&panel_id, &state.2);
            self.told.insert(panel_id, state);
        }
    }
}

fn close(panel_id: &str, host: &Host) {
    if let Err(error) = host.close_panel(panel_id) {
        tell("The tab can't be closed", &format!("{error}."), host);
    }
}

/// Shows the user a message.
fn tell(title: &str, message: &str, host: &Host) {
    // If even that fails, there is no one to tell.
    let _ = host.ask(title, message, &["OK"]);
}

export_module!(Editor);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
