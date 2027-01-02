//! The page in the options that lists all modules, where the user turns them off and on.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Response, Ui};
use pw_host::{Catalogue, Choices, FoundModule, Usage};
use pw_manifest::{ModuleManifest, Rejection};
use serde::{Deserialize, Serialize};

use crate::shortcuts::{Conflict, Shortcuts};

const VERSION: u32 = 1;

/// What the user wants of the modules, as it is saved. Apart from the shortcuts, it counts from the next start, since
/// modules can't be unloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ModuleChoices {
    version: u32,
    /// Whether a module is to be used, by ID. For the others, the program decides.
    on: BTreeMap<String, bool>,
    /// The files to use for modules that are in several, by the ID of the module.
    files: BTreeMap<String, String>,
    /// The IDs of the commands that get keys that several want, by the text of the shortcut in the manifest.
    shortcuts: BTreeMap<String, String>,
}

impl Default for ModuleChoices {
    fn default() -> Self {
        Self {
            version: VERSION,
            on: BTreeMap::new(),
            files: BTreeMap::new(),
            shortcuts: BTreeMap::new(),
        }
    }
}

impl ModuleChoices {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|error| error.to_string())
    }

    pub(crate) fn decode(json: &[u8]) -> Result<Self, String> {
        let choices: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
        if choices.version != VERSION {
            return Err(format!("it has the unknown version {}", choices.version));
        }
        Ok(choices)
    }

    /// `off_at_first` are the IDs of the modules that are off until the user turns them on.
    pub(crate) fn for_host(&self, off_at_first: &BTreeSet<String>) -> Choices {
        let all = off_at_first.iter().chain(self.on.keys());
        let off = all.filter(|id| !self.is_on(id, off_at_first));
        Choices {
            off: off.cloned().collect(),
            files: self.files.clone(),
        }
    }

    /// The commands that get keys that several want, by the text of the shortcut in the manifest.
    pub(crate) fn shortcuts(&self) -> &BTreeMap<String, String> {
        &self.shortcuts
    }

    /// The same, with a module turned off.
    fn without(&self, module_id: &str) -> Self {
        let mut choices = self.clone();
        choices.on.insert(module_id.to_owned(), false);
        choices
    }

    fn is_on(&self, module_id: &str, off_at_first: &BTreeSet<String>) -> bool {
        let chosen = self.on.get(module_id).copied();
        chosen.unwrap_or_else(|| !off_at_first.contains(module_id))
    }
}

/// The page.
#[derive(Debug, Default)]
pub(crate) struct ModulesPage {
    choices: ModuleChoices,
    /// The IDs of the modules that are off until the user turns them on.
    off_at_first: BTreeSet<String>,
    /// What becomes of the modules at the next start. `None` if that has to be found out again.
    next: Option<Vec<Usage>>,
    question: Option<Question>,
    /// The module that the user has just changed something for. What the page says about that may be out of view.
    look_at: Option<String>,
    /// Whether the choices have to be saved.
    changed: bool,
    /// Why they could not be saved.
    error: Option<String>,
}

/// Asks whether a module is to be turned off that others need.
#[derive(Debug)]
struct Question {
    module: String,
    others: Vec<String>,
}

/// What the user did.
enum Wanted {
    Turn { module: String, on: bool },
    UseFile { module: String, file: String },
    GiveShortcut { shortcut: String, command: String },
    TurnOffAnyway,
    Cancel,
}

impl ModulesPage {
    pub(crate) fn new(choices: ModuleChoices, off_at_first: BTreeSet<String>) -> Self {
        Self {
            choices,
            off_at_first,
            ..Self::default()
        }
    }

    /// The choices, if they have changed since the last call.
    pub(crate) fn take_changed(&mut self) -> Option<&ModuleChoices> {
        std::mem::take(&mut self.changed).then_some(&self.choices)
    }

    /// Says on the page why the choices could not be saved.
    pub(crate) fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, catalogue: &Catalogue, shortcuts: &Shortcuts) {
        let next = self.next.take();
        let next = next.unwrap_or_else(|| self.usages_with(&self.choices, catalogue));
        let mut usages = catalogue.found().zip(&next);
        if usages.all(|((_, now), next)| now == next) {
            ui.weak("A change counts when the program starts again.");
        } else {
            ui.strong("The changes count when the program starts again.");
        }
        if let Some(error) = &self.error {
            let color = ui.visuals().error_fg_color;
            ui.colored_label(color, format!("They could not be saved: {error}"));
        }
        let mut wanted = show_conflicts(ui, &shortcuts.conflicts());
        for (index, ((module, now), next)) in catalogue.found().zip(&next).enumerate() {
            ui.separator();
            let entry = ui.push_id(index, |ui| match &module.manifest {
                Ok(manifest) => {
                    let entry = Entry {
                        file: &module.file,
                        manifest,
                        now,
                        next,
                    };
                    let done = self.entry(ui, catalogue, &entry);
                    wanted = done.or(wanted.take());
                }
                Err(error) => {
                    ui.label(&module.file);
                    ui.weak(format!("Can't be used: {error}"));
                }
            });
            if self.look_at.is_some() && self.look_at.as_deref() == id(module) {
                self.look_at = None;
                ui.scroll_to_rect(entry.response.rect, None);
            }
        }
        if next.is_empty() {
            ui.add_space(8.0);
            ui.label("There are no modules.");
        }
        self.next = Some(next);
        if let Some(wanted) = wanted {
            self.follow(wanted, catalogue);
            ui.ctx().request_repaint();
        }
    }

    fn entry(&self, ui: &mut Ui, catalogue: &Catalogue, entry: &Entry<'_>) -> Option<Wanted> {
        let Entry {
            file,
            manifest,
            now,
            next,
        } = entry;
        let id = &manifest.id;
        let title = format!("{id} {}", manifest.version);
        let mut wanted = None;
        if is_other_file(id, next) {
            ui.label(title);
            if keep_in_view(ui.button("Use this file")).clicked() {
                let (module, file) = (id.clone(), (*file).to_owned());
                wanted = Some(Wanted::UseFile { module, file });
            }
        } else {
            let mut on = self.choices.is_on(id, &self.off_at_first);
            if keep_in_view(ui.checkbox(&mut on, title)).changed() {
                let module = id.clone();
                wanted = Some(Wanted::Turn { module, on });
            }
            wanted = self.question(ui, id).or(wanted);
            if let Usage::Rejected(Rejection::Duplicate { owner, .. }) = next {
                let button = ui.button(format!("Use it instead of {owner}"));
                if keep_in_view(button).clicked() {
                    let module = owner.clone();
                    wanted = Some(Wanted::Turn { module, on: false });
                }
            }
        }
        ui.label(describe(catalogue, id, now));
        if now != next {
            ui.label(describe_next(next));
        }
        ui.weak(format!("File: {file}"));
        for (title, content) in additions(manifest) {
            ui.weak(format!("{title}: {content}"));
        }
        wanted
    }

    /// Asks before a module is turned off that others need, below that module.
    fn question(&self, ui: &mut Ui, module_id: &str) -> Option<Wanted> {
        let question = self.question.as_ref();
        let question = question.filter(|question| question.module == module_id)?;
        let others = question.others.join(", ");
        ui.label(format!("These need it, and would be off too: {others}"));
        let buttons = ui.horizontal(|ui| {
            let turn_off = keep_in_view(ui.button("Turn off")).clicked();
            let cancel = keep_in_view(ui.button("Cancel")).clicked();
            (turn_off, cancel)
        });
        match buttons.inner {
            (true, _) => Some(Wanted::TurnOffAnyway),
            (_, true) => Some(Wanted::Cancel),
            _ => None,
        }
    }

    fn follow(&mut self, wanted: Wanted, catalogue: &Catalogue) {
        let question = self.question.take();
        match wanted {
            Wanted::Cancel => return,
            Wanted::Turn { module, on: false } => {
                self.look_at = Some(module.clone());
                let others = self.needing(&module, catalogue);
                if !others.is_empty() {
                    self.question = Some(Question { module, others });
                    return;
                }
                self.choices = self.choices.without(&module);
            }
            Wanted::Turn { module, on: true } => {
                self.look_at = Some(module.clone());
                self.choices.on.insert(module, true);
            }
            Wanted::UseFile { module, file } => {
                self.look_at = Some(module.clone());
                self.choices.files.insert(module, file);
            }
            Wanted::GiveShortcut { shortcut, command } => {
                self.choices.shortcuts.insert(shortcut, command);
            }
            Wanted::TurnOffAnyway => {
                if let Some(question) = question {
                    self.look_at = Some(question.module.clone());
                    self.choices = self.choices.without(&question.module);
                }
            }
        }
        self.next = None;
        self.changed = true;
    }

    fn usages_with(&self, choices: &ModuleChoices, catalogue: &Catalogue) -> Vec<Usage> {
        catalogue.usages_with(&choices.for_host(&self.off_at_first))
    }

    /// The IDs of the modules that would not be used any more without this one.
    fn needing(&self, module_id: &str, catalogue: &Catalogue) -> Vec<String> {
        let now = self.usages_with(&self.choices, catalogue);
        let then = self.usages_with(&self.choices.without(module_id), catalogue);
        let found = catalogue.found().map(|(module, _)| module);
        let changes = found.zip(now.iter().zip(&then));
        let lost = changes.filter_map(|(module, (now, then))| {
            let id = id(module).filter(|id| *id != module_id)?;
            (*now == Usage::Used && *then != Usage::Used).then(|| id.to_owned())
        });
        lost.collect()
    }
}

/// Lets the user choose who gets keys that several commands want.
fn show_conflicts(ui: &mut Ui, conflicts: &[Conflict]) -> Option<Wanted> {
    let mut wanted = None;
    for conflict in conflicts {
        ui.separator();
        let keys = ui.ctx().format_shortcut(&conflict.keys);
        ui.label(format!(
            "Several commands want {keys}. A choice counts at once."
        ));
        for (index, command) in conflict.commands.iter().enumerate() {
            let has_keys = index == 0;
            let title = format!("{} ({})", command.title, command.id);
            if keep_in_view(ui.radio(has_keys, title)).clicked() && !has_keys {
                wanted = Some(Wanted::GiveShortcut {
                    shortcut: conflict.shortcut.clone(),
                    command: command.id.clone(),
                });
            }
        }
    }
    wanted
}

/// A module in the list.
struct Entry<'a> {
    file: &'a str,
    manifest: &'a ModuleManifest,
    now: &'a Usage,
    /// At the next start.
    next: &'a Usage,
}

fn id(module: &FoundModule) -> Option<&str> {
    let manifest = module.manifest.as_ref().ok()?;
    Some(&manifest.id)
}

/// Whether the same module is used from another file.
fn is_other_file(module_id: &str, usage: &Usage) -> bool {
    match usage {
        Usage::OtherFile { .. } => true,
        Usage::Rejected(Rejection::Duplicate { owner, .. }) => owner == module_id,
        _ => false,
    }
}

fn describe(catalogue: &Catalogue, module_id: &str, usage: &Usage) -> String {
    match usage {
        Usage::Used if catalogue.has_failed(module_id) => "Failed".to_owned(),
        Usage::Used if catalogue.is_loaded(module_id) => "Loaded".to_owned(),
        Usage::Used => "On, but not loaded yet".to_owned(),
        Usage::Off => "Off".to_owned(),
        Usage::Waits { module } => format!("Off, since it needs {module}"),
        Usage::OtherFile { file } => format!("Not used, since it is in {file} too"),
        Usage::Rejected(reason) => format!("Can't be used: {reason}"),
        _ => "Can't be used".to_owned(),
    }
}

fn describe_next(usage: &Usage) -> String {
    match usage {
        Usage::Used => "From the next start: on".to_owned(),
        Usage::Off => "From the next start: off".to_owned(),
        Usage::Waits { module } => format!("From the next start: off, since it needs {module}"),
        Usage::OtherFile { file } => format!("From the next start: not used, but {file}"),
        Usage::Rejected(reason) => format!("From the next start, it can't be used: {reason}"),
        _ => "From the next start, it can't be used".to_owned(),
    }
}

/// What a module adds to the shell.
fn additions(manifest: &ModuleManifest) -> Vec<(&'static str, String)> {
    let adds = &manifest.contributes;
    let join = |titles: Vec<&str>| titles.join(", ");
    let titles = |titles: &mut dyn Iterator<Item = &'_ String>| {
        let titles: Vec<&str> = titles.map(String::as_str).collect();
        join(titles)
    };
    let mut additions = vec![
        (
            "Panels",
            titles(&mut adds.panels.iter().map(|one| &one.title)),
        ),
        (
            "Commands",
            titles(&mut adds.commands.iter().map(|one| &one.title)),
        ),
        (
            "Options",
            titles(&mut adds.settings.iter().map(|one| &one.title)),
        ),
        (
            "Services",
            titles(&mut manifest.provides.iter().map(|one| &one.service)),
        ),
    ];
    additions.retain(|(_, titles)| !titles.is_empty());
    additions
}

/// Scrolls to something that gets the keyboard focus.
fn keep_in_view(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

#[cfg(test)]
#[path = "modules_tests.rs"]
mod modules_tests;
