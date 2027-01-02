use std::collections::HashSet;
use std::fmt;

use semver::{Version, VersionReq};
use serde::Deserialize;

use crate::{MANIFEST_VERSION, ManifestError, Shortcut};

/// Longest ID, in bytes.
const MAX_ID: usize = 128;
/// Longest text shown to the user, in bytes.
const MAX_TEXT: usize = 256;
/// How the names of the shell's own services start.
const SHELL_PREFIX: &str = "shell.";
/// Longest end of a file name, in bytes.
const MAX_EXTENSION: usize = 20;
/// Most parts of a menu path. Deeper menus are hard to use and cost stack space.
const MAX_MENU_DEPTH: usize = 5;

/// The contents of `module.json`. Unknown fields are ignored, so that the format can grow.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct ModuleManifest {
    /// Version of the format.
    pub manifest_version: u32,
    /// Unique ID, such as `com.example.search`.
    pub id: String,
    /// Version of the module.
    pub version: Version,
    /// The number of the shell's contract that the module was built for.
    pub abi: u32,
    /// Whether the shell loads the module soon after its start, and not when something of it is first used. This is
    /// for modules that watch something and tell the user about it. All others would only make the start slower.
    #[serde(default)]
    pub start: bool,
    /// Services of other modules that it can't work without.
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// Services that it offers.
    #[serde(default)]
    pub provides: Vec<Provided>,
    /// What it adds to the shell. Using any of it loads the module.
    #[serde(default)]
    pub contributes: Contributions,
}

/// A service that a module needs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Requirement {
    /// Name of the service, such as `notes.store`.
    pub service: String,
    /// The versions that will do, such as `^1.0`.
    pub version: VersionReq,
}

/// A service that a module offers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Provided {
    /// Name of the service. Names that start with `shell.` are for the shell itself.
    pub service: String,
    /// Its version.
    pub version: Version,
}

impl Provided {
    /// A service with this name and version.
    #[must_use]
    pub fn new(service: impl Into<String>, version: Version) -> Self {
        Self {
            service: service.into(),
            version,
        }
    }
}

/// What a module adds to the shell.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Contributions {
    /// Actions of the module.
    #[serde(default)]
    pub commands: Vec<Command>,
    /// Menu items, each of which runs a command.
    #[serde(default)]
    pub menus: Vec<MenuItem>,
    /// Commands in the menu for a kind of item, which a right click opens.
    #[serde(default)]
    pub context_menus: Vec<ContextMenuItem>,
    /// Panels, shown as tabs.
    #[serde(default)]
    pub panels: Vec<PanelInfo>,
    /// Pages in the shell's window with options.
    #[serde(default)]
    pub settings: Vec<SettingsPage>,
    /// Pages in the shell's panel with the properties of what is selected.
    #[serde(default)]
    pub properties: Vec<PropertiesPage>,
    /// Texts that explain the module to the user. The shell shows them without loading the module.
    #[serde(default)]
    pub docs: Vec<Document>,
    /// Kinds of files that the module opens.
    #[serde(default)]
    pub files: Vec<FileKind>,
}

/// A kind of file that a module opens.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct FileKind {
    /// Name to show in the dialog where the user chooses a file.
    pub title: String,
    /// What the names of such files end with after a dot, such as `txt`. Lower and upper case are the same. `*` stands for
    /// all files.
    pub extensions: Vec<String>,
}

/// How much a module is made for a file. The greater one goes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Fit {
    /// It opens all files.
    Any,
    /// Its manifest names the end of the file's name.
    Kind,
}

/// Stands for all files in [`FileKind::extensions`].
const ANY_FILE: &str = "*";

impl FileKind {
    /// Whether this stands for all files.
    #[must_use]
    pub fn is_any(&self) -> bool {
        self.extensions
            .iter()
            .any(|extension| extension == ANY_FILE)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        check_text("title", &self.title)?;
        if self.extensions.is_empty() {
            return invalid(format!(
                "the kind of files {:?} has no extensions",
                self.title
            ));
        }
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+');
        for extension in &self.extensions {
            let is_usual = !extension.is_empty()
                && extension.len() <= MAX_EXTENSION
                && !extension.starts_with('.')
                && extension.chars().all(allowed);
            if !is_usual && extension != ANY_FILE {
                return invalid(format!(
                    "the extension {extension:?} must be \"*\", or have 1 to {MAX_EXTENSION} letters, digits, '.', '_', '-' or '+', and not begin with '.'"
                ));
            }
        }
        Ok(())
    }

    fn describes(&self, file_name: &str) -> bool {
        let file_name = file_name.to_lowercase();
        self.extensions.iter().any(|extension| {
            let rest = file_name.strip_suffix(&extension.to_lowercase());
            rest.is_some_and(|rest| rest.ends_with('.'))
        })
    }
}

/// A text in Markdown that comes with the module.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Document {
    /// Name to show in the list of all texts.
    pub title: String,
    /// The name of the file in the bundle, such as `charts.md`. `rustbridge bundle create` adds it with
    /// `--schema <path>:charts.md`, like `module.json`.
    pub file: String,
}

/// An action of a module.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Command {
    /// Unique ID, such as `search.open`.
    pub id: String,
    /// Name to show.
    pub title: String,
    /// A panel of the module that the shell shows, with the keyboard focus, when the command runs.
    #[serde(default)]
    pub panel: Option<String>,
    /// The kind of item, such as `notes.note`, that has to be selected for the command to run.
    #[serde(default)]
    pub needs: Option<String>,
    /// Keys that run the command, wherever the keyboard focus is. The shell shows them in the menus. It gives them to
    /// another command if that has them already.
    #[serde(default)]
    pub shortcut: Option<Shortcut>,
}

/// A menu item.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct MenuItem {
    /// The menu, any submenus and the item, separated by `/`, such as `Edit/Find`.
    pub path: String,
    /// ID of a command of the same module.
    pub command: String,
}

/// An entry in the menu for what is selected. Its text is the title of the command.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct ContextMenuItem {
    /// The kind of item that the menu is for, such as `notes.note`. It can belong to another module.
    pub kind: String,
    /// ID of a command of the same module.
    pub command: String,
}

/// A panel of a module.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct PanelInfo {
    /// Unique ID, such as `search.results`.
    pub id: String,
    /// Title of the tab.
    pub title: String,
    /// Where it opens.
    #[serde(default)]
    pub dock: Dock,
    /// Whether it is open when the shell starts.
    #[serde(default)]
    pub open: bool,
    /// Whether it can be open several times, each time with content of its own. The module opens the copies,
    /// for example in response to a command. Each has the ID with a number, such as `trend.chart#2`.
    #[serde(default)]
    pub many: bool,
}

/// A page with settings of a module. The module draws it like a panel, but the shell shows it in its window with options.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct SettingsPage {
    /// Unique ID, such as `search.settings`. No panel can have the same one.
    pub id: String,
    /// Name in the list of pages.
    pub title: String,
}

/// A page with the properties of a kind of item. The module draws it like a panel, but the shell shows it in its panel
/// with properties while such an item is selected.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct PropertiesPage {
    /// Unique ID, such as `notes.properties`. No panel or settings page can have the same one.
    pub id: String,
    /// The kind of item that the page is for, such as `notes.note`. It can belong to another module.
    pub kind: String,
    /// Name of the page, to choose it if several modules have one for this kind.
    pub title: String,
}

/// How the names of files with documentation end.
const DOCUMENT_END: &str = ".md";
/// Comes between the ID of a panel and the number of a copy. IDs can't contain it.
const COPY_MARK: char = '#';

impl PanelInfo {
    /// Whether this is the entry of the panel with that ID. If the panel can be open several times, only the
    /// IDs of copies count.
    #[must_use]
    pub fn describes(&self, panel_id: &str) -> bool {
        if !self.many {
            return self.id == panel_id;
        }
        let number = panel_id.strip_prefix(&self.id);
        let number = number.and_then(|rest| rest.strip_prefix(COPY_MARK));
        // Only the usual way to write a number, so that a copy can't have two IDs.
        number
            .is_some_and(|number| number.parse::<u32>().is_ok() && !number.starts_with(['0', '+']))
    }

    /// The ID of a copy. The number starts at 1.
    #[must_use]
    pub fn copy_id(&self, number: u32) -> String {
        format!("{}{COPY_MARK}{number}", self.id)
    }
}

/// The part of the window where a panel opens. The user can move it from there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Dock {
    /// The main area.
    #[default]
    Center,
    /// Left of the main area.
    Left,
    /// Right of the main area.
    Right,
    /// Below the main area.
    Bottom,
}

/// Read before the rest, since another version of the format can have other fields.
#[derive(Deserialize)]
struct VersionOnly {
    manifest_version: u32,
}

impl ModuleManifest {
    /// Reads a manifest and checks all that can be checked without knowing the other modules.
    ///
    /// # Errors
    ///
    /// Returns [`ManifestError`] if it can't be read, is for another version of the format, or has a
    /// value that is not allowed.
    pub fn parse(json: &[u8]) -> Result<Self, ManifestError> {
        let syntax = |error: serde_json::Error| ManifestError::Syntax(error.to_string());
        let version: VersionOnly = serde_json::from_slice(json).map_err(syntax)?;
        if version.manifest_version != MANIFEST_VERSION {
            return Err(ManifestError::UnsupportedVersion(version.manifest_version));
        }
        let manifest: Self = serde_json::from_slice(json).map_err(syntax)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Whether the module opens a file with this name, and how much it is made for that.
    #[must_use]
    pub fn opens(&self, file_name: &str) -> Option<Fit> {
        let files = &self.contributes.files;
        if files.iter().any(|kind| kind.describes(file_name)) {
            return Some(Fit::Kind);
        }
        files.iter().any(FileKind::is_any).then_some(Fit::Any)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        let Contributions {
            commands,
            menus,
            context_menus,
            panels,
            settings,
            properties,
            docs,
            files,
        } = &self.contributes;
        check_id("module", &self.id)?;
        check_ids("command", commands.iter().map(|command| &command.id))?;
        let pages = settings.iter().map(|page| &page.id);
        let pages = pages.chain(properties.iter().map(|page| &page.id));
        check_ids("panel", panels.iter().map(|panel| &panel.id).chain(pages))?;
        check_ids("provided service", self.provides.iter().map(|p| &p.service))?;
        check_ids("required service", self.requires.iter().map(|r| &r.service))?;
        // Otherwise a module could take the place of a service that a later shell has.
        let mut provides = self.provides.iter().map(|p| &p.service);
        if let Some(service) = provides.find(|service| is_reserved(service)) {
            return invalid(format!(
                "it provides the service {service}, but names with \"{SHELL_PREFIX}\" are for the shell itself"
            ));
        }
        for command in commands {
            check_text("title", &command.title)?;
            if let Some(kind) = &command.needs {
                check_id("needed item", kind)?;
            }
            let Some(id) = &command.panel else {
                continue;
            };
            match panels.iter().find(|panel| panel.id == *id) {
                None => {
                    return invalid(format!(
                        "the command {} shows the panel {id:?}, which the module does not have",
                        command.id
                    ));
                }
                Some(panel) if panel.many => {
                    return invalid(format!(
                        "the command {} can't show the panel {id:?}, since that can be open several times",
                        command.id
                    ));
                }
                Some(_) => {}
            }
        }
        for panel in panels {
            check_text("title", &panel.title)?;
            if panel.many && panel.open {
                return invalid(format!(
                    "the panel {} can be open several times, so it can't be open from the start",
                    panel.id
                ));
            }
        }
        for page in settings {
            check_text("title", &page.title)?;
        }
        for page in properties {
            check_text("title", &page.title)?;
            check_id("item", &page.kind)?;
        }
        check_ids("document", docs.iter().map(|document| &document.file))?;
        for document in docs {
            check_text("title", &document.title)?;
            // Otherwise it could be another file of the bundle, such as this one.
            if !document.file.ends_with(DOCUMENT_END) {
                return invalid(format!(
                    "the name of the document {} must end with {DOCUMENT_END}",
                    document.file
                ));
            }
        }
        files.iter().try_for_each(FileKind::validate)?;
        let has_command = |id: &String| commands.iter().any(|command| command.id == *id);
        for menu in menus {
            menu.validate()?;
            if !has_command(&menu.command) {
                return invalid(format!(
                    "the menu item {:?} runs the command {:?}, which the module does not have",
                    menu.path, menu.command
                ));
            }
        }
        for (index, item) in context_menus.iter().enumerate() {
            let ContextMenuItem { kind, command } = item;
            check_id("item", kind)?;
            if !has_command(command) {
                return invalid(format!(
                    "the menu for {kind} runs the command {command:?}, which the module does not have"
                ));
            }
            if context_menus[..index].contains(item) {
                return invalid(format!(
                    "the command {command} is listed twice in the menu for {kind}"
                ));
            }
        }
        Ok(())
    }
}

impl MenuItem {
    /// The names of the menu, any submenus and the item.
    pub fn parts(&self) -> impl Iterator<Item = &str> {
        self.path.split('/').map(str::trim)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        if !(2..=MAX_MENU_DEPTH).contains(&self.parts().count()) {
            return invalid(format!(
                "the menu path {:?} needs 2 to {MAX_MENU_DEPTH} parts, such as \"Edit/Find\"",
                self.path
            ));
        }
        self.parts().try_for_each(|part| check_text("menu", part))
    }
}

fn invalid<T>(message: String) -> Result<T, ManifestError> {
    Err(ManifestError::Invalid(message))
}

fn check_id(kind: impl fmt::Display, id: &str) -> Result<(), ManifestError> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    if id.is_empty() || id.len() > MAX_ID || !id.chars().all(allowed) {
        return invalid(format!(
            "the {kind} ID {id:?} must have 1 to {MAX_ID} letters, digits, '.', '_' or '-'"
        ));
    }
    Ok(())
}

fn is_reserved(service: &str) -> bool {
    let start = service.get(..SHELL_PREFIX.len());
    start.is_some_and(|start| start.eq_ignore_ascii_case(SHELL_PREFIX))
}

/// Checks each ID, and that none is used twice.
fn check_ids<'a>(kind: &str, ids: impl Iterator<Item = &'a String>) -> Result<(), ManifestError> {
    let mut seen = HashSet::new();
    for id in ids {
        check_id(kind, id)?;
        if !seen.insert(id) {
            return invalid(format!("the {kind} {id} is listed twice"));
        }
    }
    Ok(())
}

fn check_text(kind: &str, text: &str) -> Result<(), ManifestError> {
    if text.trim().is_empty() || text.len() > MAX_TEXT || text.chars().any(char::is_control) {
        return invalid(format!(
            "the {kind} {text:?} must have 1 to {MAX_TEXT} bytes, and no line breaks"
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod manifest_tests;
