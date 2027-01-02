use std::collections::BTreeMap;

use egui::{Context, Event, Key, KeyboardShortcut, Modifiers};
use pw_manifest::{Command, ModuleManifest, Shortcut};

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

/// Finds a command by its name.
const FIND_COMMAND: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::P);

/// Lets the user choose a file to open. The same in all programs, also in those without modules for files.
const OPEN_FILE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);

/// Gives the window the whole screen.
const FULL_SCREEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F11);

/// The keys of the shell's own commands. A menu shows the first ones of a command. [`reserved`] has those that a manifest
/// could name too.
pub(crate) fn own() -> [(KeyboardShortcut, Action); 12] {
    let keys = KeyboardShortcut::new;
    // Elsewhere, text fields delete a word with Ctrl+W, so a slip would close a tab.
    let close = if cfg!(target_os = "macos") {
        Key::W
    } else {
        Key::F4
    };
    [
        (keys(Modifiers::NONE, Key::F1), Action::ShowDocumentation),
        (keys(Modifiers::NONE, Key::F6), Action::NextPanel),
        (keys(Modifiers::SHIFT, Key::F6), Action::PreviousPanel),
        // Opens the menus, or closes them.
        (keys(Modifiers::NONE, Key::F10), Action::OpenMenus),
        (keys(Modifiers::SHIFT, Key::F10), Action::OpenSelectionMenu),
        (keys(Modifiers::NONE, Key::Menu), Action::OpenSelectionMenu),
        (FIND_COMMAND, Action::FindCommand),
        (OPEN_FILE, Action::OpenFile),
        (FULL_SCREEN, Action::FullScreen),
        (keys(Modifiers::COMMAND, Key::Comma), Action::ShowOptions),
        (keys(Modifiers::COMMAND, close), Action::CloseTab),
        (keys(Modifiers::COMMAND, Key::Q), Action::Exit),
    ]
}

/// The shortcuts of commands, built once from the manifests.
#[derive(Debug, Default)]
pub(crate) struct Shortcuts {
    entries: Vec<Entry>,
    refused: Vec<Refused>,
    /// The commands that the user has chosen, by the text of their shortcut in the manifest.
    chosen: BTreeMap<String, String>,
}

/// Several commands of modules that want the same keys.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Conflict {
    /// The keys as in a manifest.
    pub(crate) shortcut: String,
    pub(crate) keys: KeyboardShortcut,
    /// The first one has the keys.
    pub(crate) commands: Vec<Name>,
}

#[derive(Debug)]
struct Entry {
    keys: KeyboardShortcut,
    command: Name,
}

/// A shortcut that its command does not get.
#[derive(Debug)]
struct Refused {
    /// The keys as in a manifest.
    shortcut: String,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Name {
    pub(crate) id: String,
    pub(crate) title: String,
}

impl Shortcuts {
    /// If several commands want the same keys, the first one gets them, or the one that the user has chosen. `chosen` has
    /// the IDs of such commands, by the text of their shortcut in the manifest.
    pub(crate) fn new<'a>(
        manifests: impl Iterator<Item = &'a ModuleManifest>,
        chosen: &BTreeMap<String, String>,
    ) -> Self {
        let mut shortcuts = Self {
            chosen: chosen.clone(),
            ..Self::default()
        };
        let commands = manifests.flat_map(|manifest| &manifest.contributes.commands);
        let with_keys = commands.filter_map(|command| {
            let shortcut = command.shortcut.as_ref()?;
            Some((command, shortcut, keys(shortcut)?))
        });
        let is_chosen = |command: &Command, shortcut: &Shortcut| {
            chosen.get(&shortcut.to_string()) == Some(&command.id)
        };
        let (first, others): (Vec<_>, Vec<_>) =
            with_keys.partition(|(command, shortcut, _)| is_chosen(command, shortcut));
        for (command, shortcut, keys) in first.into_iter().chain(others) {
            shortcuts.add(command, shortcut, keys);
        }
        shortcuts
    }

    fn add(&mut self, command: &Command, shortcut: &Shortcut, keys: KeyboardShortcut) {
        let command = Name {
            id: command.id.clone(),
            title: command.title.clone(),
        };
        let owner = self.entries.iter().find(|entry| entry.keys == keys);
        let owner = owner.map(|entry| Reason::Command(entry.command.clone()));
        if let Some(reason) = reserved(keys).or(owner) {
            self.refused.push(Refused {
                shortcut: shortcut.to_string(),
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
    /// do. It gets the keys of the others, like any other key, and also those in `taken`, which it wants to have itself. A
    /// key that is held down runs most commands once.
    pub(crate) fn take(
        &self,
        events: &mut Vec<Event>,
        offered: &[Standard],
        taken: &[Shortcut],
    ) -> Vec<Action> {
        let taken: Vec<KeyboardShortcut> = taken.iter().filter_map(keys).collect();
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
            if taken.iter().any(is_pressed) {
                return true;
            }
            let mut offered = offered.iter();
            if let Some(standard) = offered.find(|one| one.keys().iter().any(is_pressed)) {
                if !repeat || standard.repeats() {
                    actions.push(Action::Standard(*standard));
                }
                return false;
            }
            let mut entries = self.entries.iter();
            let mut own = own().into_iter();
            let action = if let Some((_, action)) = own.find(|(keys, _)| is_pressed(keys)) {
                action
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

    /// The first keys for an action, in the way that is usual on this system. Menus have no room for more.
    pub(crate) fn text(&self, ctx: &Context, action: &Action) -> Option<String> {
        let keys = self.all_keys(action);
        keys.first().map(|keys| ctx.format_shortcut(keys))
    }

    /// Like [`Shortcuts::text`], with all keys for the action.
    pub(crate) fn all_texts(&self, ctx: &Context, action: &Action) -> Vec<String> {
        let keys = self.all_keys(action);
        keys.iter().map(|keys| ctx.format_shortcut(keys)).collect()
    }

    fn all_keys(&self, action: &Action) -> Vec<KeyboardShortcut> {
        match action {
            Action::RunCommand(command_id) => {
                let mut entries = self.entries.iter();
                let entry = entries.find(|entry| entry.command.id == *command_id);
                entry.map(|entry| entry.keys).into_iter().collect()
            }
            Action::Standard(standard) => standard.keys().to_vec(),
            Action::Text(command) => vec![command.keys()],
            Action::Zoom(zoom) => vec![zoom.keys()],
            _ => {
                let own = own().into_iter().filter(|(_, one)| one == action);
                own.map(|(keys, _)| keys).collect()
            }
        }
    }

    /// The keys that several commands want, each time with the one first that has them.
    pub(crate) fn conflicts(&self) -> Vec<Conflict> {
        let mut conflicts: Vec<Conflict> = Vec::new();
        for refused in &self.refused {
            let Reason::Command(owner) = &refused.reason else {
                continue;
            };
            let mut others = conflicts.iter_mut();
            if let Some(conflict) = others.find(|one| one.shortcut == refused.shortcut) {
                conflict.commands.push(refused.command.clone());
            } else {
                conflicts.push(Conflict {
                    shortcut: refused.shortcut.clone(),
                    keys: refused.keys,
                    commands: vec![owner.clone(), refused.command.clone()],
                });
            }
        }
        conflicts
    }

    /// The commands that did not get their shortcut, and why. Those are left out for which the user has decided it.
    pub(crate) fn problems(&self, ctx: &Context) -> impl Iterator<Item = String> {
        let is_problem = |refused: &&Refused| match &refused.reason {
            Reason::Command(owner) => self.chosen.get(&refused.shortcut) != Some(&owner.id),
            _ => true,
        };
        self.refused.iter().filter(is_problem).map(|refused| {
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
        // With 0, egui resets the size of everything. The others are the same on all systems, so that a module does not
        // lose its shortcut on one of them.
        (true, Key::F4 | Key::Q | Key::Num0) | (false, Key::F1 | Key::F6 | Key::F10) => {
            Some(Reason::Shell)
        }
        _ if [FIND_COMMAND, OPEN_FILE, FULL_SCREEN].contains(&keys) => Some(Reason::Shell),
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
