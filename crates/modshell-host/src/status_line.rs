use std::cell::{Cell, RefCell};

use modshell_abi::message::{Answer, AnswerResult, Request};
use modshell_abi::status_line::{
    END_TASK, NOTIFY, NewNotice, NewTask, NoticeLevel, SERVICE, SET_TEXT, START_TASK, TaskUpdate,
    UPDATE_TASK,
};
use modshell_abi::{AbiError, decode, encode, status};

use crate::text::{lines, one_line, shorten};

/// Longest text of the status line, in characters.
const MAX_TEXT: usize = 200;
/// Longest text that says how far a task is, in characters.
const MAX_TASK_TEXT: usize = 100;
/// Longest notification, in characters.
const MAX_NOTICE: usize = 500;
/// Most tasks of one module, and most notifications of one that the user has not closed.
const MAX_OPEN: usize = 20;

/// Something that takes a module a while.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Task {
    /// Tells it apart from all others.
    pub id: u64,
    /// ID of the module that works on it.
    pub module: String,
    /// What is being done.
    pub title: String,
    /// How far it is, in words. Can be empty.
    pub text: String,
    /// The part that is done, from 0 to 1. `None` if that is not known.
    pub progress: Option<f32>,
    /// Whether the user can cancel it.
    pub can_cancel: bool,
    /// Whether the user has cancelled it. The module has not stopped yet.
    pub cancelled: bool,
}

/// A notification of a module.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Notice {
    /// Tells it apart from all other notifications.
    pub id: u64,
    /// ID of the module.
    pub module: String,
    /// How long it stays.
    pub level: NoticeLevel,
    /// The text, which can have several lines.
    pub text: String,
}

/// What modules want the status line and the notifications to say. Modules are meant by their index.
#[derive(Debug, Default)]
pub(crate) struct StatusLine {
    /// The text, and the module that set it.
    text: RefCell<Option<(usize, String)>>,
    /// The oldest one comes first.
    tasks: RefCell<Vec<(usize, Task)>>,
    /// The oldest one comes first.
    notices: RefCell<Vec<Notice>>,
    last_notice: Cell<u64>,
}

/// What a call has done.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Nothing that can be seen.
    Unchanged,
    Changed,
    /// This task is over.
    Ended(u64),
}

/// Why a call was refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// For the module, from [`status`].
    pub(crate) code: i32,
    pub(crate) reason: String,
}

impl StatusLine {
    pub(crate) fn text(&self) -> Option<String> {
        let text = self.text.borrow();
        text.as_ref().map(|(_, text)| text.clone())
    }

    pub(crate) fn tasks(&self) -> Vec<Task> {
        let tasks = self.tasks.borrow();
        tasks.iter().map(|(_, task)| task.clone()).collect()
    }

    pub(crate) fn notices(&self) -> Vec<Notice> {
        self.notices.borrow().clone()
    }

    /// Answers a call that needs no time.
    pub(crate) fn call(
        &self,
        caller: usize,
        module: &str,
        method: &str,
        payload: &[u8],
    ) -> Result<Outcome, Refusal> {
        match method {
            SET_TEXT => Ok(self.set_text(caller, &decode::<String>(payload)?)),
            NOTIFY => self.notify(module, &decode(payload)?),
            UPDATE_TASK => self.update(caller, &decode(payload)?),
            END_TASK => self.end(caller, decode(payload)?),
            START_TASK => refuse(format!("{SERVICE}/{START_TASK} only answers later")),
            _ => refuse(format!("no method {SERVICE}/{}", shorten(method))),
        }
    }

    fn set_text(&self, caller: usize, text: &str) -> Outcome {
        let text = one_line(text.trim(), MAX_TEXT);
        let mut current = self.text.borrow_mut();
        let has_changed = if text.is_empty() {
            // Modules may say at any time that they have nothing to say. That leaves the text of another one.
            current.take_if(|(module, _)| *module == caller).is_some()
        } else {
            let new = Some((caller, text));
            let has_changed = *current != new;
            *current = new;
            has_changed
        };
        if has_changed {
            Outcome::Changed
        } else {
            Outcome::Unchanged
        }
    }

    pub(crate) fn notify(&self, module: &str, new: &NewNotice) -> Result<Outcome, Refusal> {
        let text = lines(new.text.trim(), MAX_NOTICE);
        if text.is_empty() {
            return refuse("a notification needs a text".to_owned());
        }
        let mut notices = self.notices.borrow_mut();
        let own = notices.iter().filter(|notice| notice.module == module);
        // The same can happen many times.
        if own
            .clone()
            .any(|notice| notice.text == text && notice.level == new.level)
        {
            return Ok(Outcome::Unchanged);
        }
        if own.count() >= MAX_OPEN {
            return refuse(format!(
                "{MAX_OPEN} notifications of this module are open already"
            ));
        }
        let id = self.last_notice.get() + 1;
        self.last_notice.set(id);
        notices.push(Notice {
            id,
            module: module.to_owned(),
            level: new.level,
            text,
        });
        Ok(Outcome::Changed)
    }

    /// Notes a task. The error says why that is not possible.
    pub(crate) fn start(
        &self,
        caller: usize,
        module: &str,
        request: &Request,
    ) -> Result<(), String> {
        let call = &request.call;
        if call.method != START_TASK {
            let method = shorten(&call.method);
            return Err(format!("no method {SERVICE}/{method} that answers later"));
        }
        let new: NewTask = decode(&call.payload).map_err(|error| unreadable(&error))?;
        let mut tasks = self.tasks.borrow_mut();
        let own = tasks.iter().filter(|(module, _)| *module == caller);
        if own.count() >= MAX_OPEN {
            return Err(format!("{MAX_OPEN} tasks of this module are open already"));
        }
        let task = Task {
            id: request.id,
            module: module.to_owned(),
            title: shorten(new.title.trim()),
            text: String::new(),
            progress: None,
            can_cancel: new.can_cancel,
            cancelled: false,
        };
        tasks.push((caller, task));
        Ok(())
    }

    fn update(&self, caller: usize, update: &TaskUpdate) -> Result<Outcome, Refusal> {
        let mut tasks = self.tasks.borrow_mut();
        let mut own = tasks.iter_mut().filter(|(module, _)| *module == caller);
        let Some((_, task)) = own.find(|(_, task)| task.id == update.id) else {
            return Err(no_task());
        };
        let text = one_line(update.text.trim(), MAX_TASK_TEXT);
        let progress = update.progress.filter(|progress| progress.is_finite());
        let progress = progress.map(|progress| progress.clamp(0.0, 1.0));
        if task.text == text && task.progress == progress {
            return Ok(Outcome::Unchanged);
        }
        task.text = text;
        task.progress = progress;
        Ok(Outcome::Changed)
    }

    fn end(&self, caller: usize, id: u64) -> Result<Outcome, Refusal> {
        let mut tasks = self.tasks.borrow_mut();
        let mut all = tasks.iter();
        let index = all.position(|(module, task)| *module == caller && task.id == id);
        tasks.remove(index.ok_or_else(no_task)?);
        Ok(Outcome::Ended(id))
    }

    /// Notes that the user wants a task to stop. Returns the answer for its module, unless that has it already.
    pub(crate) fn cancel(&self, id: u64) -> Option<Answer> {
        let mut tasks = self.tasks.borrow_mut();
        let mut all = tasks.iter_mut().map(|(_, task)| task);
        let task = all.find(|task| task.id == id && task.can_cancel && !task.cancelled)?;
        task.cancelled = true;
        Some(over(id, true))
    }

    pub(crate) fn close_notice(&self, id: u64) {
        self.notices.borrow_mut().retain(|notice| notice.id != id);
    }

    /// Takes away the text and the tasks of a module that failed. Returns whether there were any. Its notifications
    /// stay: what they say has happened all the same.
    pub(crate) fn module_failed(&self, module: usize) -> bool {
        let mut text = self.text.borrow_mut();
        let had_text = text.take_if(|(owner, _)| *owner == module).is_some();
        let mut tasks = self.tasks.borrow_mut();
        let before = tasks.len();
        tasks.retain(|(owner, _)| *owner != module);
        had_text || tasks.len() < before
    }
}

/// The answer to [`START_TASK`].
pub(crate) fn over(id: u64, cancelled: bool) -> Answer {
    let result = match encode(&cancelled) {
        Ok(answer) => AnswerResult::Done(answer),
        Err(error) => AnswerResult::Failed(error.to_string()),
    };
    Answer { id, result }
}

impl From<AbiError> for Refusal {
    fn from(error: AbiError) -> Self {
        Self {
            code: status::PROVIDER_FAILED,
            reason: unreadable(&error),
        }
    }
}

fn unreadable(error: &AbiError) -> String {
    format!("the request can't be read: {error}")
}

fn refuse(reason: String) -> Result<Outcome, Refusal> {
    let code = status::PROVIDER_FAILED;
    Err(Refusal { code, reason })
}

fn no_task() -> Refusal {
    Refusal {
        code: status::NOT_FOUND,
        reason: "the module has no such task".to_owned(),
    }
}

#[cfg(test)]
#[path = "status_line_tests.rs"]
mod status_line_tests;
