use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use modshell_abi::dialogs::{self, FileFilter, OpenFile, Question, SaveFile};
use modshell_abi::message::{Answer, AnswerResult, Request};
use modshell_abi::{decode, encode};
use serde::Serialize;

use crate::drag::shorten;

/// Longest text of a question, in characters.
const MAX_TEXT: usize = 5000;
/// Most buttons of a question.
const MAX_BUTTONS: usize = 5;
/// Longest file name that is suggested, in bytes. File systems allow 255.
const MAX_FILE_NAME: usize = 200;
/// Most kinds of files to choose from, and most extensions of each.
const MAX_FILTERS: usize = 20;
/// Longest extension, in bytes.
const MAX_EXTENSION: usize = 20;

/// Something that a module asks the user. The shell shows it, and says what the user chose with
/// [`Catalogue::answer_dialog`](crate::Catalogue::answer_dialog).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Dialog {
    /// Tells it apart from all others.
    pub id: u64,
    /// ID of the module that asks.
    pub module: String,
    /// Title, in one line. Can be empty.
    pub title: String,
    /// What it is about.
    pub content: DialogContent,
}

/// What a [`Dialog`] is about.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DialogContent {
    /// A text with one button or more.
    Question {
        /// The text, which can have several lines.
        text: String,
        /// Labels of the buttons.
        buttons: Vec<String>,
    },
    /// The user chooses a file that exists.
    OpenFile {
        /// The kinds of files to choose from. Empty for all files.
        filters: Vec<FileFilter>,
    },
    /// The user chooses where to save a file.
    SaveFile {
        /// The name that is suggested. Can be empty.
        file_name: String,
        /// The kinds of files to choose from. Empty for all files.
        filters: Vec<FileFilter>,
    },
}

/// What the user did with a [`Dialog`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DialogChoice {
    /// Clicked a button of a question, by index.
    Button(usize),
    /// Chose a file.
    File(PathBuf),
    /// Closed it without a choice.
    Nothing,
    /// Never saw it. The text says why.
    NotShown(String),
}

/// The dialogs of all modules that are not answered yet. Modules are meant by their index.
#[derive(Debug, Default)]
pub(crate) struct Dialogs {
    /// The oldest one comes first.
    open: RefCell<Vec<(usize, Rc<Dialog>)>>,
}

impl Dialogs {
    /// Notes a dialog that a module wants. The error says what is wrong with it.
    pub(crate) fn open(
        &self,
        caller: usize,
        module: &str,
        request: &Request,
    ) -> Result<(), String> {
        let (title, content) = read(&request.call.method, &request.call.payload)?;
        let dialog = Dialog {
            id: request.id,
            module: module.to_owned(),
            title: shorten(&title),
            content,
        };
        self.open.borrow_mut().push((caller, Rc::new(dialog)));
        Ok(())
    }

    /// The oldest dialog of each module. The others wait, so that no module can fill the screen.
    pub(crate) fn shown(&self) -> Vec<Rc<Dialog>> {
        let mut callers = Vec::new();
        let open = self.open.borrow();
        let first = open.iter().filter(|(caller, _)| {
            let is_first = !callers.contains(caller);
            callers.push(*caller);
            is_first
        });
        first.map(|(_, dialog)| Rc::clone(dialog)).collect()
    }

    /// Closes a dialog, and returns the answer for its module. `None` if it is gone already.
    pub(crate) fn answer(&self, id: u64, choice: DialogChoice) -> Option<Answer> {
        let mut open = self.open.borrow_mut();
        let index = open.iter().position(|(_, dialog)| dialog.id == id)?;
        let (_, dialog) = open.remove(index);
        let result = match result(&dialog.content, choice) {
            Ok(answer) => AnswerResult::Done(answer),
            Err(reason) => AnswerResult::Failed(reason),
        };
        Some(Answer { id, result })
    }

    /// Closes the dialogs of a module that failed. Returns whether there were any.
    pub(crate) fn module_failed(&self, module: usize) -> bool {
        let mut open = self.open.borrow_mut();
        let before = open.len();
        open.retain(|(caller, _)| *caller != module);
        open.len() < before
    }
}

/// The answer as the module gets it.
fn result(content: &DialogContent, choice: DialogChoice) -> Result<Vec<u8>, String> {
    fn encoded(answer: &Option<impl Serialize>) -> Result<Vec<u8>, String> {
        encode(answer).map_err(|error| error.to_string())
    }
    match (content, choice) {
        (_, DialogChoice::NotShown(reason)) => Err(reason),
        // Encoded in the same way for each kind.
        (_, DialogChoice::Nothing) => encoded(&None::<u32>),
        (DialogContent::Question { buttons, .. }, DialogChoice::Button(index))
            if index < buttons.len() =>
        {
            encoded(&u32::try_from(index).ok())
        }
        (
            DialogContent::OpenFile { .. } | DialogContent::SaveFile { .. },
            DialogChoice::File(path),
        ) => {
            let path = path.into_os_string().into_string();
            let path = path.map_err(|_| "the path of the file is not Unicode")?;
            encoded(&Some(path))
        }
        _ => Err("the shell gave an answer that does not fit the dialog".to_owned()),
    }
}

/// Reads and checks a request. Returns the title, and the rest.
fn read(method: &str, payload: &[u8]) -> Result<(String, DialogContent), String> {
    let unreadable = |error| format!("the request can't be read: {error}");
    match method {
        dialogs::ASK => {
            let question: Question = decode(payload).map_err(unreadable)?;
            let content = DialogContent::Question {
                text: clean_text(&question.text),
                buttons: clean_buttons(&question.buttons)?,
            };
            Ok((question.title, content))
        }
        dialogs::OPEN_FILE => {
            let open: OpenFile = decode(payload).map_err(unreadable)?;
            let filters = clean_filters(&open.filters)?;
            Ok((open.title, DialogContent::OpenFile { filters }))
        }
        dialogs::SAVE_FILE => {
            let save: SaveFile = decode(payload).map_err(unreadable)?;
            let content = DialogContent::SaveFile {
                file_name: clean_file_name(&save.file_name),
                filters: clean_filters(&save.filters)?,
            };
            Ok((save.title, content))
        }
        _ => Err(format!(
            "no method {}/{}",
            dialogs::SERVICE,
            shorten(method)
        )),
    }
}

fn clean_text(text: &str) -> String {
    let mut chars = text.chars().filter(|c| *c == '\n' || !c.is_control());
    let mut clean: String = chars.by_ref().take(MAX_TEXT).collect();
    if chars.next().is_some() {
        clean.push('…');
    }
    clean
}

fn clean_buttons(buttons: &[String]) -> Result<Vec<String>, String> {
    if !(1..=MAX_BUTTONS).contains(&buttons.len()) {
        return Err(format!("a question needs 1 to {MAX_BUTTONS} buttons"));
    }
    let buttons: Vec<String> = buttons.iter().map(|label| shorten(label)).collect();
    if buttons.iter().any(|label| label.trim().is_empty()) {
        return Err("a button has no label".to_owned());
    }
    Ok(buttons)
}

/// A name that every system allows, and that can't lead to another directory.
fn clean_file_name(name: &str) -> String {
    let allowed = |c: char| !c.is_control() && !r#"/\:*?"<>|"#.contains(c);
    let mut clean = String::new();
    for c in name.trim_start().chars() {
        let c = if allowed(c) { c } else { '_' };
        if clean.len() + c.len_utf8() > MAX_FILE_NAME {
            break;
        }
        clean.push(c);
    }
    // Windows drops them. This also leaves nothing of "..".
    clean.trim_end_matches(['.', ' ']).to_owned()
}

fn clean_filters(filters: &[FileFilter]) -> Result<Vec<FileFilter>, String> {
    let counts = filters.iter().map(|filter| filter.extensions.len());
    if filters.len() > MAX_FILTERS || counts.max().is_some_and(|count| count > MAX_FILTERS) {
        return Err(format!(
            "at most {MAX_FILTERS} kinds of files and {MAX_FILTERS} extensions of each are possible"
        ));
    }
    let clean = filters.iter().map(|filter| {
        let extensions = filter.extensions.iter();
        if filter.extensions.is_empty() || !extensions.clone().all(|e| is_extension(e)) {
            return Err(format!(
                "the kind of files {:?} needs extensions such as \"txt\"",
                shorten(&filter.name)
            ));
        }
        Ok(FileFilter {
            name: shorten(&filter.name),
            extensions: extensions.cloned().collect(),
        })
    });
    clean.collect()
}

/// Whether it has nothing that means something else in a pattern for file names.
fn is_extension(extension: &str) -> bool {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+');
    (1..=MAX_EXTENSION).contains(&extension.len())
        && !extension.starts_with('.')
        && extension.chars().all(allowed)
}

#[cfg(test)]
#[path = "dialogs_tests.rs"]
mod dialogs_tests;
