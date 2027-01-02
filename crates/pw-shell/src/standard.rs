use egui::{Key, KeyboardShortcut, Modifiers};
use pw_host::StandardCommand;

const COMMAND: Modifiers = Modifiers::COMMAND;
const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// A command that many panels have. The shell has the menu item and the keys, and the panel does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standard {
    Save,
    SaveAs,
    Undo,
    Redo,
    Find,
}

impl Standard {
    pub(crate) const ALL: [Self; 5] =
        [Self::Save, Self::SaveAs, Self::Undo, Self::Redo, Self::Find];

    /// The menu and the item.
    pub(crate) fn path(self) -> [&'static str; 2] {
        match self {
            Self::Save => ["File", "Save"],
            Self::SaveAs => ["File", "Save as…"],
            Self::Undo => ["Edit", "Undo"],
            Self::Redo => ["Edit", "Redo"],
            Self::Find => ["Edit", "Find"],
        }
    }

    /// The first one is shown in the menu.
    pub(crate) fn keys(self) -> &'static [KeyboardShortcut] {
        const SAVE: &[KeyboardShortcut] = &[KeyboardShortcut::new(COMMAND, Key::S)];
        const SAVE_AS: &[KeyboardShortcut] = &[KeyboardShortcut::new(COMMAND_SHIFT, Key::S)];
        const UNDO: &[KeyboardShortcut] = &[KeyboardShortcut::new(COMMAND, Key::Z)];
        const REDO: &[KeyboardShortcut] = &[
            KeyboardShortcut::new(COMMAND_SHIFT, Key::Z),
            KeyboardShortcut::new(COMMAND, Key::Y),
        ];
        const FIND: &[KeyboardShortcut] = &[KeyboardShortcut::new(COMMAND, Key::F)];
        match self {
            Self::Save => SAVE,
            Self::SaveAs => SAVE_AS,
            Self::Undo => UNDO,
            Self::Redo => REDO,
            Self::Find => FIND,
        }
    }

    /// Whether it goes on for as long as the keys are held down.
    pub(crate) fn repeats(self) -> bool {
        matches!(self, Self::Undo | Self::Redo)
    }

    /// `None` for saving, which is not only for commands: the shell also asks for it before it closes.
    pub(crate) fn command(self) -> Option<StandardCommand> {
        match self {
            Self::Save => None,
            Self::SaveAs => Some(StandardCommand::SaveAs),
            Self::Undo => Some(StandardCommand::Undo),
            Self::Redo => Some(StandardCommand::Redo),
            Self::Find => Some(StandardCommand::Find),
        }
    }
}
