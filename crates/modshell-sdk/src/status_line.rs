//! What belongs to [`Host::set_status`], [`Host::notify`] and [`Host::start_task`].

pub use modshell_abi::status_line::NoticeLevel;
use modshell_abi::status_line::{
    END_TASK, NOTIFY, NewNotice, NewTask, SERVICE, SET_TEXT, START_TASK, TaskUpdate, UPDATE_TASK,
};
use modshell_abi::{AbiError, decode, encode};

use crate::{CallError, Host, RequestId, ServiceError};

/// Whether the user has cancelled a task. Otherwise it was over because of [`Host::end_task`]. `answer` is what
/// [`UiModule::answered`](crate::UiModule::answered) gets.
///
/// # Errors
///
/// Returns [`ServiceError`] if the task was never shown, since 20 tasks of the module are open already.
pub fn was_cancelled(answer: Result<Vec<u8>, ServiceError>) -> Result<bool, ServiceError> {
    decode(&answer?).map_err(ServiceError::new)
}

/// The status line of the shell. The manifest has to list `shell.status`, version `^1`, in `requires`.
///
/// Like all calls apart from [`Host::request_repaint`], these are for the UI thread. A thread that works on a task
/// keeps how far it is, and calls [`Host::request_repaint`]. [`UiModule::woken`](crate::UiModule::woken) is the place
/// to pass that on.
impl Host {
    /// Sets the text of the status line, in one line of up to 200 characters. All modules share it, and the last one
    /// wins. An empty text takes away the one of this module, but not that of another one.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the service is not in the module's `requires`.
    pub fn set_status(&self, text: &str) -> Result<(), CallError> {
        self.call_status(SET_TEXT, encode(&text))
    }

    /// Shows a notification over a corner of the window, with up to 500 characters. One that says the same as another
    /// one that is still open is not shown again.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the service is not in the module's `requires`, and
    /// [`CallError::ProviderFailed`] if the text is empty, or if 20 of the module are open already.
    pub fn notify(&self, level: NoticeLevel, text: &str) -> Result<(), CallError> {
        let text = text.to_owned();
        self.call_status(NOTIFY, encode(&NewNotice { level, text }))
    }

    /// Shows in the status line that a task is under way, such as "Loading". The module calls [`Host::end_task`] when
    /// it is done.
    ///
    /// With `can_cancel`, there is a button to cancel it. Then
    /// [`UiModule::answered`](crate::UiModule::answered) is called with the ID that is returned here, and
    /// [`was_cancelled`] says yes. The task stays in the status line until the module has stopped it and calls
    /// [`Host::end_task`]. Without the button, or if nobody clicks it, the answer comes after [`Host::end_task`], and
    /// says no.
    ///
    /// # Errors
    ///
    /// As for [`Host::request_service`].
    pub fn start_task(&self, title: &str, can_cancel: bool) -> Result<RequestId, CallError> {
        let task = NewTask {
            title: title.to_owned(),
            can_cancel,
        };
        let task = encode(&task).map_err(|_| CallError::Internal)?;
        self.request_service(SERVICE, START_TASK, &task)
    }

    /// Says how far a task is: in words, such as "3 of 10 files", and as a part from 0 to 1 if that is known. Both
    /// replace what was there before.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the task is over.
    pub fn update_task(
        &self,
        task: RequestId,
        text: &str,
        progress: Option<f32>,
    ) -> Result<(), CallError> {
        let update = TaskUpdate {
            id: task.0,
            text: text.to_owned(),
            progress,
        };
        self.call_status(UPDATE_TASK, encode(&update))
    }

    /// Takes a task away, since it is done, has failed or has stopped.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the task is over already.
    pub fn end_task(&self, task: RequestId) -> Result<(), CallError> {
        self.call_status(END_TASK, encode(&task.0))
    }

    fn call_status(
        &self,
        method: &str,
        request: Result<Vec<u8>, AbiError>,
    ) -> Result<(), CallError> {
        let request = request.map_err(|_| CallError::Internal)?;
        self.call_service(SERVICE, method, &request).map(drop)
    }
}

#[cfg(test)]
#[path = "status_line_tests.rs"]
mod status_line_tests;
