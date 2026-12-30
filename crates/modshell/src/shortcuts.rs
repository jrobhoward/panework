use egui::{Context, Event, Key, KeyboardShortcut, Modifiers};
use modshell_manifest::{Command, ModuleManifest, Shortcut};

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

    /// Takes the shortcuts out of the events, so that no panel sees them. Returns the IDs of the commands to run.
    ///
    /// A key that is held down runs its command once.
    pub(crate) fn take(&self, events: &mut Vec<Event>) -> Vec<String> {
        let mut commands = Vec::new();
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
            let mut entries = self.entries.iter();
            let Some(entry) = entries.find(|entry| is_pressed(entry.keys, *key, *modifiers)) else {
                return true;
            };
            if !repeat {
                commands.push(entry.command.id.clone());
            }
            false
        });
        commands
    }

    /// The shortcut of a command, in the way that is usual on this system.
    pub(crate) fn text(&self, ctx: &Context, command_id: &str) -> Option<String> {
        let mut entries = self.entries.iter();
        let entry = entries.find(|entry| entry.command.id == command_id)?;
        Some(ctx.format_shortcut(&entry.keys))
    }

    /// The commands that did not get their shortcut, and why.
    pub(crate) fn problems(&self, ctx: &Context) -> impl Iterator<Item = String> {
        self.refused.iter().map(|refused| {
            let Name { id, title } = &refused.command;
            let keys = ctx.format_shortcut(&refused.keys);
            let reason = match &refused.reason {
                Reason::Text => format!("text fields need {keys}"),
                Reason::Shell => format!("the shell or the system needs {keys}"),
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
        (true, Key::Q | Key::Num0) | (false, Key::F6) => Some(Reason::Shell),
        _ => None,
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
