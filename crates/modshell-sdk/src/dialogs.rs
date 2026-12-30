//! Reads the answers of [`Host::ask`], [`Host::open_file`] and [`Host::save_file`], which arrive in
//! [`UiModule::answered`](crate::UiModule::answered).

use std::path::PathBuf;

use modshell_abi::dialogs::{
    ASK, FileFilter, OPEN_FILE, OpenFile, Question, SAVE_FILE, SERVICE, SaveFile,
};
use modshell_abi::{decode, encode};

use crate::{CallError, Host, RequestId, ServiceError};

/// The index of the button that the user clicked. `None` if they closed the dialog without that.
///
/// # Errors
///
/// Returns [`ServiceError`] if the question was not shown, for example since it had no buttons.
pub fn chosen_button(answer: Result<Vec<u8>, ServiceError>) -> Result<Option<usize>, ServiceError> {
    let button: Option<u32> = decode(&answer?).map_err(ServiceError::new)?;
    // Not larger than the number of buttons.
    Ok(button.and_then(|index| usize::try_from(index).ok()))
}

/// The absolute path of the file that the user chose. `None` if they closed the dialog without that.
///
/// # Errors
///
/// Returns [`ServiceError`] if the dialog could not be shown, or if the path is not Unicode.
pub fn chosen_file(answer: Result<Vec<u8>, ServiceError>) -> Result<Option<PathBuf>, ServiceError> {
    let path: Option<String> = decode(&answer?).map_err(ServiceError::new)?;
    Ok(path.map(PathBuf::from))
}

/// The dialogs of the shell. The manifest has to list `shell.dialogs`, version `^1`, in `requires`.
///
/// They don't stop anything: the module and all others go on meanwhile. The answer arrives in
/// [`UiModule::answered`](crate::UiModule::answered), with the ID that is returned here. Only the oldest dialog of
/// a module is shown. The next one follows when that is answered.
impl Host {
    /// Asks the user something, or shows a message if there is only one button. There can be up to 5 buttons.
    /// `text` can have several lines. [`chosen_button`] reads the answer.
    ///
    /// # Errors
    ///
    /// As for [`Host::request_service`].
    pub fn ask(&self, title: &str, text: &str, buttons: &[&str]) -> Result<RequestId, CallError> {
        let question = Question {
            title: title.to_owned(),
            text: text.to_owned(),
            buttons: owned(buttons),
        };
        let question = encode(&question).map_err(|_| CallError::Internal)?;
        self.request_service(SERVICE, ASK, &question)
    }

    /// Lets the user choose a file that exists, in the system's dialog. The module opens it. [`chosen_file`] reads
    /// the answer.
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
    ) -> Result<RequestId, CallError> {
        let open = OpenFile {
            title: title.to_owned(),
            filters: filters(kinds),
        };
        let open = encode(&open).map_err(|_| CallError::Internal)?;
        self.request_service(SERVICE, OPEN_FILE, &open)
    }

    /// Lets the user choose where to save a file, in the system's dialog. `file_name` is suggested. The module
    /// writes the file, and replaces one that is there: the dialog has asked about that. [`chosen_file`] reads the
    /// answer.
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
    ) -> Result<RequestId, CallError> {
        let save = SaveFile {
            title: title.to_owned(),
            file_name: file_name.to_owned(),
            filters: filters(kinds),
        };
        let save = encode(&save).map_err(|_| CallError::Internal)?;
        self.request_service(SERVICE, SAVE_FILE, &save)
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
