use egui::{Context, Event, Key, KeyboardShortcut, Modifiers};
use modshell_manifest::{Command, ModuleManifest, Shortcut};

use crate::menu::Action;
use crate::standard::Standard;

/// Letters that text fields use together with Ctrl or Command, for example to copy. Those of egui react to most of them
/// with Shift too.
const TEXT_KEYS: [Key; 10] = [
    Key::A,
    Key::C,
    Key::H,
    Key::K,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
];

/// Opens the menus, or closes them.
const MENUS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F10);
/// Open the menu for what is selected, or close it. No manifest can name the second key.
const SELECTION_MENU: [KeyboardShortcut; 2] = [
    KeyboardShortcut::new(Modifiers::SHIFT, Key::F10),
    KeyboardShortcut::new(Modifiers::NONE, Key::Menu),
];
/// Finds a command by its name.
const FIND_COMMAND: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::P);
/// Opens the options. No module can want these keys, since a manifest can't name the comma.
const OPTIONS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);

/// The shortcuts of commands, built once from the manifests.
#[derive(Debug, Default)]
pub(crate) struct Shortcuts {
    entries: Vec<Entry>,
    refused: Vec<Refused>,
}

#[derive(Debug)]
struct Entry {
    keys: KeyboardShortcut,
    command: Name,
}

/// A shortcut that its command does not get.
#[derive(Debug)]
struct Refused {
    keys: KeyboardShortcut,
    command: Name,
    reason: Reason,
}

/// Why something else has the keys.
#[derive(Debug)]
enum Reason {
    Text,
    Shell,
    Standard(Standard),
    Command(Name),
}

/// A command, in the way that the user and the author of the module know it.
#[derive(Debug, Clone)]
struct Name {
    id: String,
    title: String,
}

impl Shortcuts {
    /// If several commands want the same keys, the first one gets them.
    pub(crate) fn new<'a>(manifests: impl Iterator<Item = &'a ModuleManifest>) -> Self {
        let mut shortcuts = Self::default();
        for command in manifests.flat_map(|manifest| &manifest.contributes.commands) {
            if let Some(keys) = command.shortcut.as_ref().and_then(keys) {
                shortcuts.add(command, keys);
            }
        }
        shortcuts
    }

    fn add(&mut self, command: &Command, keys: KeyboardShortcut) {
        let command = Name {
            id: command.id.clone(),
            title: command.title.clone(),
        };
        let owner = self.entries.iter().find(|entry| entry.keys == keys);
        let owner = owner.map(|entry| Reason::Command(entry.command.clone()));
        if let Some(reason) = reserved(keys).or(owner) {
            self.refused.push(Refused {
                keys,
                command,
                reason,
            });
        } else {
            self.entries.push(Entry { keys, command });
        }
    }

    /// Takes the shortcuts out of the events, so that no panel sees them. Returns what to do.
    ///
    /// Those of the shell itself are among them. `offered` are the standard commands that the panel with the focus can
    /// do. It gets the keys of the others, like any other key. A key that is held down runs most commands once.
    pub(crate) fn take(&self, events: &mut Vec<Event>, offered: &[Standard]) -> Vec<Action> {
        let mut actions = Vec::new();
        events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let is_pressed = |keys: &KeyboardShortcut| is_pressed(*keys, *key, *modifiers);
            let mut offered = offered.iter();
            if let Some(standard) = offered.find(|one| one.keys().iter().any(is_pressed)) {
                if !repeat || standard.repeats() {
                    actions.push(Action::Standard(*standard));
                }
                return false;
            }
            let mut entries = self.entries.iter();
            let action = if is_pressed(&MENUS) {
                Action::OpenMenus
            } else if SELECTION_MENU.iter().any(is_pressed) {
                Action::OpenSelectionMenu
            } else if is_pressed(&FIND_COMMAND) {
                Action::FindCommand
            } else if is_pressed(&OPTIONS) {
                Action::ShowOptions
            } else if let Some(entry) = entries.find(|entry| is_pressed(&entry.keys)) {
                Action::RunCommand(entry.command.id.clone())
            } else {
                return true;
            };
            if !repeat {
                actions.push(action);
            }
            false
        });
        actions
    }

    /// The keys for an action, in the way that is usual on this system.
    pub(crate) fn text(&self, ctx: &Context, action: &Action) -> Option<String> {
        let keys = match action {
            Action::RunCommand(command_id) => {
                let mut entries = self.entries.iter();
                &entries.find(|entry| entry.command.id == *command_id)?.keys
            }
            Action::Standard(standard) => standard.keys().first()?,
            Action::OpenMenus => &MENUS,
            Action::OpenSelectionMenu => SELECTION_MENU.first()?,
            Action::FindCommand => &FIND_COMMAND,
            Action::ShowOptions => &OPTIONS,
            Action::ShowPanel(_)
            | Action::Minimize
            | Action::UseLayout(_)
            | Action::ManageLayouts
            | Action::ResetLayout
            | Action::ShowAbout => {
                return None;
            }
        };
        Some(ctx.format_shortcut(keys))
    }

    /// The commands that did not get their shortcut, and why.
    pub(crate) fn problems(&self, ctx: &Context) -> impl Iterator<Item = String> {
        self.refused.iter().map(|refused| {
            let Name { id, title } = &refused.command;
            let keys = ctx.format_shortcut(&refused.keys);
            let reason = match &refused.reason {
                Reason::Text => format!("text fields need {keys}"),
                Reason::Shell => format!("the shell or the system needs {keys}"),
                Reason::Standard(standard) => {
                    format!("{keys} belongs to {}", standard.path().join("/"))
                }
                Reason::Command(Name { id, title }) => {
                    format!("{keys} belongs to \"{title}\" ({id})")
                }
            };
            format!("The command \"{title}\" ({id}) has no shortcut, since {reason}.")
        })
    }
}

fn keys(shortcut: &Shortcut) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    modifiers.command = shortcut.has_mod();
    modifiers.shift = shortcut.has_shift();
    let key = Key::from_name(shortcut.key())?;
    Some(KeyboardShortcut::new(modifiers, key))
}

/// Why no command can have these keys, if that is so.
fn reserved(keys: KeyboardShortcut) -> Option<Reason> {
    let KeyboardShortcut {
        modifiers,
        logical_key,
    } = keys;
    match (modifiers.command, logical_key) {
        (true, key) if TEXT_KEYS.contains(&key) => Some(Reason::Text),
        // Quits on macOS, without asking the shell. With 0, egui resets the size of everything.
        (true, Key::Q | Key::Num0) | (false, Key::F6 | Key::F10) => Some(Reason::Shell),
        _ if keys == FIND_COMMAND => Some(Reason::Shell),
        _ => {
            let mut standard = Standard::ALL.into_iter();
            let standard = standard.find(|standard| standard.keys().contains(&keys));
            standard.map(Reason::Standard)
        }
    }
}

/// Whether exactly these keys were pressed. With others in addition, they can type a character: AltGr is Ctrl and Alt on
/// Windows.
fn is_pressed(keys: KeyboardShortcut, key: Key, modifiers: Modifiers) -> bool {
    // Command and Ctrl together are something else on macOS, but not for egui.
    let has_both = modifiers.mac_cmd && modifiers.ctrl;
    key == keys.logical_key && modifiers.matches_exact(keys.modifiers) && !has_both
}

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod shortcuts_tests;
