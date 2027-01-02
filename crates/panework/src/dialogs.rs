use std::path::PathBuf;

use pw_abi::dialogs::{
    ASK, FileFilter, OPEN_FILE, OpenFile, Question, SAVE_FILE, SERVICE, SaveFile,
};
use pw_abi::encode;

use crate::{CallError, Host, RequestId};

/// The dialogs of the shell. The manifest has to list `shell.dialogs`, version `^1`, in `requires`.
///
/// They don't stop anything: the module and all others go on meanwhile. The answer arrives in
/// [`UiModule::answered`](crate::UiModule::answered), for the ID that is returned here. It is an error if the dialog
/// could not be shown. Only the oldest dialog of a module is shown. The next one follows when that is answered.
impl Host {
    /// Asks the user something, or shows a message if there is only one button. There can be up to 5 buttons.
    /// `text` can have several lines. The answer is the index of the button, or `None` if the user closed the dialog
    /// without one.
    ///
    /// # Errors
    ///
    /// As for [`Host::request_service`].
    pub fn ask(
        &self,
        title: &str,
        text: &str,
        buttons: &[&str],
    ) -> Result<RequestId<Option<usize>>, CallError> {
        let question = Question {
            title: title.to_owned(),
            text: text.to_owned(),
            buttons: owned(buttons),
        };
        let question = encode(&question).map_err(|_| CallError::Internal)?;
        self.request_bytes(SERVICE, ASK, question)
    }

    /// Lets the user choose a file that exists, in the system's dialog. The module opens it. The answer is its absolute
    /// path, or `None` if the user closed the dialog without one.
    ///
    /// Each kind of files has a name and extensions, such as `("Text", &["txt"])`. Without any, all files can be
    /// chosen.
    ///
    /// # Errors
    ///
    /// As for [`Host::request_service`].
    pub fn open_file(
        &self,
        title: &str,
        kinds: &[(&str, &[&str])],
    ) -> Result<RequestId<Option<PathBuf>>, CallError> {
        let open = OpenFile {
            title: title.to_owned(),
            filters: filters(kinds),
        };
        let open = encode(&open).map_err(|_| CallError::Internal)?;
        self.request_bytes(SERVICE, OPEN_FILE, open)
    }

    /// Lets the user choose where to save a file, in the system's dialog. `file_name` is suggested. The module
    /// writes the file, and replaces one that is there: the dialog has asked about that. The answer is the same as
    /// for [`Host::open_file`].
    ///
    /// The kinds of files are the same as in [`Host::open_file`]. The path can have another extension all the same,
    /// or none.
    ///
    /// # Errors
    ///
    /// As for [`Host::request_service`].
    pub fn save_file(
        &self,
        title: &str,
        file_name: &str,
        kinds: &[(&str, &[&str])],
    ) -> Result<RequestId<Option<PathBuf>>, CallError> {
        let save = SaveFile {
            title: title.to_owned(),
            file_name: file_name.to_owned(),
            filters: filters(kinds),
        };
        let save = encode(&save).map_err(|_| CallError::Internal)?;
        self.request_bytes(SERVICE, SAVE_FILE, save)
    }
}

fn filters(kinds: &[(&str, &[&str])]) -> Vec<FileFilter> {
    let filters = kinds.iter().map(|(name, extensions)| FileFilter {
        name: (*name).to_owned(),
        extensions: owned(extensions),
    });
    filters.collect()
}

fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|&text| text.to_owned()).collect()
}

#[cfg(test)]
#[path = "dialogs_tests.rs"]
mod dialogs_tests;
