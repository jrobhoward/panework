use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use pw_abi::message::{
    self, AnswerResult, DragStart, PanelState, Selection, SelectionItem, ServiceRequest,
};
use pw_abi::{HostApi, encode, status};
use pw_service::{Message, Method};

use crate::egui::Rect;
use crate::reply::Ticket;
use crate::{CallError, DropZone, RequestId, ServiceError, Waker, drag, taken_keys};

/// The shell, as seen by a module. Cheap to clone.
///
/// It stays on the shell's UI thread. For other threads, there is [`Host::waker`]:
///
/// ```compile_fail
/// fn send<T: Send>() {}
/// send::<panework::Host>();
/// ```
///
/// ```
/// fn send<T: Send + Sync>() {}
/// send::<panework::Waker>();
/// ```
#[derive(Debug, Clone)]
pub struct Host {
    /// Has a pointer, so the compiler keeps it from moving to other threads.
    api: HostApi,
}

impl Host {
    pub(crate) fn new(api: HostApi) -> Self {
        Self { api }
    }

    /// Calls a service of another module, which is loaded if needed. The service has to be in this
    /// module's `requires`. Returns when the other module has answered.
    ///
    /// # Errors
    ///
    /// Returns [`CallError`] if the call did not get an answer that can be read. This is part of normal operation: the
    /// other module may have failed, or may be waiting for this one.
    pub fn call_service<Q: Message, A: Message>(
        &self,
        method: Method<Q, A>,
        request: &Q,
    ) -> Result<A, CallError> {
        let answer = self.call_bytes(method.service(), method.name(), request.encode()?)?;
        Ok(A::decode(&answer)?)
    }

    /// Like [`Host::call_service`], for a request that is encoded already.
    pub(crate) fn call_bytes(
        &self,
        service: &str,
        method: &str,
        request: Vec<u8>,
    ) -> Result<Vec<u8>, CallError> {
        let request = service_request(service, method, request)?;
        let mut response: Option<Vec<u8>> = None;
        let sink_ctx = (&raw mut response).cast();
        // SAFETY: the table is valid until the process exits. `request` and `response` live until the
        // call returns, and `store` is the sink that expects a pointer to such a `response`.
        let code = unsafe {
            (self.api.call_service)(
                self.api.ctx,
                request.as_ptr(),
                request.len(),
                store,
                sink_ctx,
            )
        };
        check(code)?;
        response.ok_or(CallError::Internal)
    }

    /// Asks a service of another module for something that can take a while. The service has to be in this
    /// module's `requires`. Returns at once. The other module gets the request after the frame, and is loaded if
    /// needed. [`UiModule::answered`](crate::UiModule::answered) gets the answer, which opens with the ID returned
    /// here.
    ///
    /// Each request is answered once, also if the other module fails. Only when the shell closes, there may be no
    /// answer any more.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the service is not in the module's `requires`, and
    /// [`CallError::Internal`] if 1000 requests of this module wait for an answer.
    pub fn request_service<Q: Message, A: Message>(
        &self,
        method: Method<Q, A>,
        request: &Q,
    ) -> Result<RequestId<A>, CallError> {
        self.request_bytes(method.service(), method.name(), request.encode()?)
    }

    /// Like [`Host::request_service`], for a request that is encoded already.
    pub(crate) fn request_bytes<A>(
        &self,
        service: &str,
        method: &str,
        request: Vec<u8>,
    ) -> Result<RequestId<A>, CallError> {
        let request = service_request(service, method, request)?;
        let mut id = 0;
        // SAFETY: the table is valid until the process exits, and `request` and `id` until the call returns.
        let code = unsafe {
            (self.api.request_service)(self.api.ctx, request.as_ptr(), request.len(), &raw mut id)
        };
        check(code)?;
        Ok(RequestId::new(id))
    }

    /// The right to answer this request of another module.
    pub(crate) fn ticket(&self, id: u64) -> Ticket {
        let host = self.clone();
        Ticket::new(move |answer| {
            // Fails only if nobody waits for it any more.
            let _ = host.answer(id, answer);
        })
    }

    fn answer(&self, id: u64, answer: Result<Vec<u8>, ServiceError>) -> Result<(), CallError> {
        let result = match answer {
            Ok(answer) => AnswerResult::Done(answer),
            Err(error) => AnswerResult::Failed(error.to_string()),
        };
        let answer = encode(&message::Answer { id, result }).map_err(|_| CallError::Internal)?;
        // SAFETY: the table is valid until the process exits, and `answer` until the call returns.
        let code = unsafe { (self.api.answer)(self.api.ctx, answer.as_ptr(), answer.len()) };
        check(code)
    }

    /// Runs a command of another module, as if it were chosen in a menu. The shell then shows the panel
    /// that belongs to the command.
    ///
    /// Some commands need something to be selected. [`Host::set_selection`] can be called right before: the
    /// other module hears of the selection before it runs the command.
    ///
    /// # Errors
    ///
    /// Returns [`CallError`] if the command did not run. A module's own commands are always refused with
    /// [`CallError::Busy`], since the module is running already.
    pub fn run_command(&self, command_id: &str) -> Result<(), CallError> {
        // SAFETY: the table is valid until the process exits, and `command_id` until the call returns.
        let code =
            unsafe { (self.api.run_command)(self.api.ctx, command_id.as_ptr(), command_id.len()) };
        check(code)
    }

    /// Tells the modules that use a service of this one that it would answer differently now. They hear
    /// it after the frame, through [`UiModule::service_changed`](crate::UiModule::service_changed).
    /// Calling it often costs little: several changes in one frame are passed on as one.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the service is not in this module's `provides`.
    pub fn service_changed(&self, service: &str) -> Result<(), CallError> {
        // SAFETY: the table is valid until the process exits, and `service` until the call returns.
        let code =
            unsafe { (self.api.service_changed)(self.api.ctx, service.as_ptr(), service.len()) };
        check(code)
    }

    /// Says what the user selected, in place of what was selected before in any module. The others hear it
    /// after the frame, through [`UiModule::selection_changed`](crate::UiModule::selection_changed).
    ///
    /// Call it when the user selects something, and not in response to `selection_changed`: two modules
    /// could then take turns without end. Selecting the same again does nothing. No items clear the
    /// selection, but only if it came from this module.
    ///
    /// # Errors
    ///
    /// Returns [`CallError`] if the selection was not taken over. The limit is 1 MiB in all, so select a
    /// name or number of something large, and let a service return the rest.
    pub fn set_selection(&self, items: &[SelectionItem]) -> Result<(), CallError> {
        let selection = Selection {
            items: items.to_vec(),
        };
        let selection = encode(&selection).map_err(|_| CallError::Internal)?;
        // SAFETY: the table is valid until the process exits, and `selection` until the call returns.
        let code =
            unsafe { (self.api.set_selection)(self.api.ctx, selection.as_ptr(), selection.len()) };
        check(code)
    }

    /// Starts to drag items out of the panel that is being drawn. Call it from
    /// [`UiModule::ui`](crate::UiModule::ui), when a widget's `drag_started()` is true. The shell shows
    /// `label` at the pointer. Panels of all modules can accept the items, also those of this one.
    ///
    /// Several items can be the same thing in different forms, such as a note and its [`kind::TEXT`]. The
    /// receiver then picks the one it knows.
    ///
    /// [`UiModule::drag_ended`](crate::UiModule::drag_ended) tells how it ended.
    ///
    /// [`kind::TEXT`]: crate::kind::TEXT
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if no panel of this module is being drawn, [`CallError::Busy`] if
    /// something is being dragged already, and [`CallError::Internal`] if the items are over 1 MiB in all.
    pub fn start_drag(&self, label: &str, items: &[SelectionItem]) -> Result<(), CallError> {
        let start = DragStart {
            label: label.to_owned(),
            items: items.to_vec(),
        };
        let start = encode(&start).map_err(|_| CallError::Internal)?;
        // SAFETY: the table is valid until the process exits, and `start` until the call returns.
        let code = unsafe { (self.api.start_drag)(self.api.ctx, start.as_ptr(), start.len()) };
        check(code)
    }

    /// Accepts items of these kinds that the user drags to `rect`, a part of the panel that is being drawn.
    /// Call it in every frame. Only the kinds are known until the user lets go.
    ///
    /// All dropped items are returned, also those of other kinds. Their data comes from another module:
    /// check it.
    pub fn drop_zone(&self, rect: Rect, kinds: &[&str]) -> DropZone {
        drag::zone(rect, kinds, || {
            // SAFETY: the table is valid until the process exits.
            let code = unsafe { (self.api.accept_drop)(self.api.ctx) };
            // Fails only outside of a panel, and nothing is dragged there.
            let _ = check(code);
        })
    }

    /// Has the shell leave some keys to the panel that is being drawn, instead of using them as shortcuts. They are written
    /// as in a manifest, such as `Mod+F`. This is for panels with keys of their own, such as an editor with those of Vim.
    ///
    /// Call it from [`UiModule::ui`](crate::UiModule::ui) in every frame in which the keys would mean something. They
    /// arrive as events of egui while the panel has the keyboard focus. Everywhere else, they stay shortcuts.
    ///
    /// Some keys stay with the shell in any case: F6, F10 and `Mod+Shift+P`, each with or without Shift if it has none.
    /// With them, the user can leave every panel. Older shells use all keys as shortcuts.
    pub fn take_keys(&self, keys: &[&str]) {
        taken_keys::add(keys);
    }

    /// A part of the panel to draw into with the GPU. Call it from [`UiModule::ui`](crate::UiModule::ui) each
    /// time, draw, and submit that to [`Canvas::queue`](crate::Canvas::queue). Then show it with
    /// [`Canvas::texture_id`](crate::Canvas::texture_id), for example with `ui.image((id, size))`.
    ///
    /// `name` is unique within the panel. `size` is in points, as for a widget. The canvas keeps what was
    /// drawn until its size changes, or the panel is drawn without asking for it.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::Unavailable`] if the shell can't share its GPU. It can on macOS, and on Linux with
    /// Vulkan 1.3 or later, unless it was started with OpenGL. The panel should then say so.
    /// [`CallError::NotFound`] means that no panel of this module is being drawn.
    #[cfg(feature = "wgpu")]
    pub fn canvas(
        &self,
        ui: &crate::egui::Ui,
        name: impl std::hash::Hash,
        size: crate::egui::Vec2,
    ) -> Result<crate::Canvas, CallError> {
        crate::canvas::get(ui, name, size, |id, [width, height], canvas| {
            // SAFETY: the table is valid until the process exits, and `canvas` until the call returns. Its
            // `size` is set.
            check(unsafe { (self.api.canvas)(self.api.ctx, id, width, height, canvas) })
        })
    }

    /// Opens another copy of a panel that the manifest marks with `many`, and returns its ID, such as
    /// `trend.chart#2`. The shell shows it after the frame, and [`UiModule::ui`](crate::UiModule::ui) gets that
    /// ID. Copies are still open when the shell starts again, so keep what belongs to each of them in the
    /// module's state. If there is something about this ID already, it is out of date.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the module has no such panel, and [`CallError::Internal`] if 100
    /// copies are open.
    pub fn open_panel(&self, panel_id: &str) -> Result<String, CallError> {
        let mut copy: Option<Vec<u8>> = None;
        let sink_ctx = (&raw mut copy).cast();
        // SAFETY: the table is valid until the process exits. `panel_id` and `copy` live until the call
        // returns, and `store` is the sink that expects a pointer to such a `copy`.
        let code = unsafe {
            (self.api.open_panel)(
                self.api.ctx,
                panel_id.as_ptr(),
                panel_id.len(),
                store,
                sink_ctx,
            )
        };
        check(code)?;
        let copy = copy.and_then(|copy| String::from_utf8(copy).ok());
        copy.ok_or(CallError::Internal)
    }

    /// Shows a panel of this module after the frame, and gives it the keyboard focus.
    ///
    /// With the ID of a settings page, this opens the shell's options at that page. That is useful for a module that can
    /// do nothing before the user has set something up. With the ID of a page with properties, this opens the panel
    /// for those.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the module has no such panel or page, or if it is a copy that is not open.
    pub fn show_panel(&self, panel_id: &str) -> Result<(), CallError> {
        // SAFETY: the table is valid until the process exits, and `panel_id` until the call returns.
        let code =
            unsafe { (self.api.show_panel)(self.api.ctx, panel_id.as_ptr(), panel_id.len()) };
        check(code)
    }

    /// Sets the title on the tab of a panel of this module, and whether it is marked as modified. An empty
    /// title stands for the one in the manifest. Saying the same again costs little, so this can be called in
    /// each frame.
    ///
    /// Mark a panel as modified if it has changes that would be lost. The shell then asks the user before it
    /// closes a copy of a panel, or itself, and calls [`UiModule::save_panel`](crate::UiModule::save_panel) if
    /// they are to be saved.
    ///
    /// # Errors
    ///
    /// Returns [`CallError::NotFound`] if the module has no such panel, or if it is a copy that is not open.
    pub fn set_panel(&self, panel_id: &str, title: &str, modified: bool) -> Result<(), CallError> {
        let state = PanelState {
            panel_id: panel_id.to_owned(),
            title: title.to_owned(),
            modified,
        };
        let state = encode(&state).map_err(|_| CallError::Internal)?;
        // SAFETY: the table is valid until the process exits, and `state` until the call returns.
        let code = unsafe { (self.api.set_panel)(self.api.ctx, state.as_ptr(), state.len()) };
        check(code)
    }

    /// What another thread needs to wake this module, for example when it is done. See [`Waker`].
    pub fn waker(&self) -> Waker {
        Waker::new(&self.api)
    }
}

fn service_request(service: &str, method: &str, payload: Vec<u8>) -> Result<Vec<u8>, CallError> {
    let request = ServiceRequest {
        service: service.to_owned(),
        method: method.to_owned(),
        payload,
    };
    encode(&request).map_err(|_| CallError::Internal)
}

fn check(code: i32) -> Result<(), CallError> {
    match code {
        status::OK => Ok(()),
        status::NOT_FOUND => Err(CallError::NotFound),
        status::BUSY => Err(CallError::Busy),
        status::PROVIDER_FAILED => Err(CallError::ProviderFailed),
        status::NOT_SELECTED => Err(CallError::NotSelected),
        status::UNAVAILABLE => Err(CallError::Unavailable),
        // Also `WRONG_THREAD`, since a `Host` can't leave its thread.
        _ => Err(CallError::Internal),
    }
}

/// Copies what the host returns out of its memory.
///
/// # Safety
///
/// `sink_ctx` is null or points to an `Option<Vec<u8>>` that nothing else uses. `data` is null or
/// points to `len` bytes.
unsafe extern "C" fn store(sink_ctx: *mut c_void, data: *const u8, len: usize) {
    // A panic must not reach the host. The response is then missing, which is an error.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller guarantees that a pointer that is not null can be used like this.
        let response = unsafe { sink_ctx.cast::<Option<Vec<u8>>>().as_mut() };
        if let Some(response) = response
            && !data.is_null()
            && isize::try_from(len).is_ok()
        {
            // SAFETY: not null and not too long, checked above. The caller guarantees the rest.
            *response = Some(unsafe { slice::from_raw_parts(data, len) }.to_vec());
        }
    }));
}

#[cfg(test)]
#[path = "host_tests.rs"]
pub(crate) mod host_tests;
