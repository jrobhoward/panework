//! What belongs to [`Host::set_available_commands`] and
//! [`UiModule::standard_command`](crate::UiModule::standard_command).

use pw_abi::commands::{AvailableCommands, SERVICE, SET_AVAILABLE};
use pw_abi::encode;

use crate::egui::{Event, Id, Key, Modifiers, Ui};
use crate::{CallError, Host};

pub use pw_abi::commands::StandardCommand;

/// Has a text field of egui undo or redo a change, and gives it the keyboard focus. Other commands do nothing.
///
/// Call it in [`UiModule::ui`](crate::UiModule::ui) before the field is added, with the ID that the field gets with
/// `TextEdit::id`.
pub fn undo_in_text_field(ui: &Ui, field: Id, command: StandardCommand) {
    let modifiers = match command {
        StandardCommand::Undo => Modifiers::COMMAND,
        StandardCommand::Redo => Modifiers::COMMAND | Modifiers::SHIFT,
        StandardCommand::Find | StandardCommand::SaveAs => return,
    };
    ui.memory_mut(|memory| memory.request_focus(field));
    // egui has no function for this, but the field knows these keys on all systems.
    let key = Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    ui.input_mut(|input| input.events.push(key));
}

/// Commands that the shell has menu items and keys for. The manifest has to list `shell.commands`, version `^1`, in
/// `requires`.
impl Host {
    /// Says which standard commands a panel of this module can do at the moment. The shell then calls
    /// [`UiModule::standard_command`](crate::UiModule::standard_command) when the user wants one of them there. This
    /// replaces what was said before. Saying the same again costs little, so this can be called in each frame.
    ///
    /// While a panel offers a command, it does not see the keys of that command, such as Ctrl+Z. Otherwise it gets them
    /// like all others, so a text field can undo without this. Then it only lacks the menu item.
    ///
    /// For [`StandardCommand::SaveAs`], the manifest has to ask for version `^1.1`. A panel that offers it lets the user
    /// choose a file with [`Host::save_file`], and shows what is in that file afterwards.
    ///
    /// Save is not one of them: a panel can be saved if it is marked as modified with [`Host::set_panel`].
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the module has no such panel, if it is a copy that is not open, or if the
    /// service is not in the module's `requires`.
    pub fn set_available_commands(
        &self,
        panel_id: &str,
        commands: &[StandardCommand],
    ) -> Result<(), CallError> {
        let available = AvailableCommands {
            panel_id: panel_id.to_owned(),
            commands: commands.to_owned(),
        };
        let available = encode(&available).map_err(|_| CallError::Internal)?;
        self.call_bytes(SERVICE, SET_AVAILABLE, available).map(drop)
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod commands_tests;
