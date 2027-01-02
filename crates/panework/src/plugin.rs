use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::path::Path;

use pw_abi::commands::PanelCommand;
use pw_abi::message::{
    AnswerResult, CommandRequest, Drag, DragEnd, OpenFile, Opened, PanelRequest, Selection,
    ServiceChange,
};
use pw_abi::{FrameIn, HostApi, decode_known, encode, message};
use rustbridge::{
    Plugin, PluginContext, PluginError, PluginHandle, PluginResult, async_trait,
    register_binary_handler,
};

use crate::panel::PanelContext;
use crate::{Answer, Host, Request, ServiceError, UiModule, drag};

/// Connects a [`UiModule`] to rustbridge. Used by [`export_module!`](crate::export_module).
pub struct ModulePlugin<M>(PhantomData<fn() -> M>);

impl<M> Default for ModulePlugin<M> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<M> fmt::Debug for ModulePlugin<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ModulePlugin")
    }
}

#[async_trait]
impl<M: UiModule + Default> Plugin for ModulePlugin<M> {
    async fn on_start(&self, _ctx: &PluginContext) -> PluginResult<()> {
        register_binary_handler(message::ATTACH, attach::<M>);
        register_binary_handler(message::FRAME, frame);
        register_binary_handler(message::COMMAND, command);
        register_binary_handler(message::SERVICE, service);
        register_binary_handler(message::SAVE_STATE, save_state);
        register_binary_handler(message::RESTORE_STATE, restore_state);
        register_binary_handler(message::SERVICE_CHANGED, service_changed);
        register_binary_handler(message::SELECTION_CHANGED, selection_changed);
        register_binary_handler(message::DRAG, drag_over);
        register_binary_handler(message::DRAG_ENDED, drag_ended);
        register_binary_handler(message::SAVE_PANEL, save_panel);
        register_binary_handler(message::PANEL_CLOSED, panel_closed);
        register_binary_handler(message::CLOSING, closing);
        register_binary_handler(message::REQUEST, request_later);
        register_binary_handler(message::ANSWER, answered);
        register_binary_handler(message::WOKEN, woken);
        register_binary_handler(message::STANDARD_COMMAND, standard_command);
        register_binary_handler(message::OPEN_FILE, open_file);
        Ok(())
    }

    async fn handle_request(
        &self,
        _ctx: &PluginContext,
        type_tag: &str,
        _payload: &[u8],
    ) -> PluginResult<Vec<u8>> {
        Err(PluginError::UnknownMessageType(type_tag.to_owned()))
    }

    async fn on_stop(&self, _ctx: &PluginContext) -> PluginResult<()> {
        Ok(())
    }
}

struct Runtime {
    module: Box<dyn UiModule>,
    host: Host,
    panels: HashMap<String, PanelContext>,
}

thread_local! {
    /// The state lives here because rustbridge's binary handlers are plain functions. It belongs to
    /// the shell's UI thread, the only one that sends these messages.
    ///
    /// It is never dropped. When a thread ends, libraries that the module uses may have dropped their own
    /// thread-local state already. wgpu then panics, which would abort the shell while it closes.
    static RUNTIME: RefCell<Option<ManuallyDrop<Runtime>>> = const { RefCell::new(None) };
}

fn handler_error(message: impl fmt::Display) -> PluginError {
    PluginError::HandlerError(message.to_string())
}

fn attach<M: UiModule + Default>(
    _handle: &PluginHandle,
    request: &[u8],
) -> Result<Vec<u8>, PluginError> {
    // SAFETY: only the host sends `ATTACH`, and it sends the bytes of its own table.
    let api = unsafe { HostApi::from_bytes(request) }.map_err(handler_error)?;
    RUNTIME.with(|cell| {
        let mut runtime = cell.try_borrow_mut().map_err(handler_error)?;
        if runtime.is_some() {
            // The system maps a library once per process, so a second load shares this state.
            return Err(handler_error("this module library is already in use"));
        }
        *runtime = Some(ManuallyDrop::new(Runtime {
            module: Box::new(M::default()),
            host: Host::new(api),
            panels: HashMap::new(),
        }));
        Ok(Vec::new())
    })
}

/// Runs `body` with the module. The state stays borrowed meanwhile. If that leads to another message
/// for this module, the borrow fails and the message is refused, instead of panicking. The host refuses
/// it before that.
fn with_runtime<T>(
    body: impl FnOnce(&mut Runtime) -> Result<T, PluginError>,
) -> Result<T, PluginError> {
    RUNTIME.with(|cell| {
        let mut runtime = cell.try_borrow_mut().map_err(handler_error)?;
        let runtime = runtime.as_mut();
        body(runtime.ok_or_else(|| handler_error("not attached on this thread"))?)
    })
}

fn frame(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let input: FrameIn = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let Runtime {
            module,
            host,
            panels,
        } = runtime;
        let panel_id = input.panel_id.clone();
        let panel = panels
            .entry(panel_id.clone())
            .or_insert_with(PanelContext::new);
        let output = panel.run(input, |ui| module.ui(&panel_id, ui, host));
        #[cfg(feature = "wgpu")]
        crate::canvas::finish();
        // It was for this frame only.
        drag::set(None);
        encode(&output).map_err(handler_error)
    })
}

fn command(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let CommandRequest { command_id } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.command(&command_id, &runtime.host);
        Ok(Vec::new())
    })
}

fn open_file(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let OpenFile { path } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let result = runtime.module.open_file(Path::new(&path), &runtime.host);
        let refused = result.err().map(|reason| reason.to_string());
        encode(&Opened { refused }).map_err(handler_error)
    })
}

fn service(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let (request, slot) = Request::waiting(decode_known(request).map_err(handler_error)?);
    with_runtime(|runtime| {
        runtime.module.serve(request, &runtime.host);
        slot.take().map_err(handler_error)
    })
}

fn request_later(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let message::Request { id, call } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        module.serve(Request::patient(call, host.ticket(id)), host);
        Ok(Vec::new())
    })
}

fn answered(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let message::Answer { id, result } = decode_known(request).map_err(handler_error)?;
    let answer = match result {
        AnswerResult::Done(answer) => Ok(answer),
        AnswerResult::Failed(reason) => Err(ServiceError::new(reason)),
    };
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        module.answered(Answer::new(id, answer), host);
        Ok(Vec::new())
    })
}

fn woken(_handle: &PluginHandle, _request: &[u8]) -> Result<Vec<u8>, PluginError> {
    with_runtime(|runtime| {
        runtime.module.woken(&runtime.host);
        Ok(Vec::new())
    })
}

fn service_changed(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let ServiceChange { service } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.service_changed(&service, &runtime.host);
        Ok(Vec::new())
    })
}

fn selection_changed(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let Selection { items } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.selection_changed(&items, &runtime.host);
        Ok(Vec::new())
    })
}

fn drag_over(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let drag: Drag = decode_known(request).map_err(handler_error)?;
    drag::set(Some(drag));
    Ok(Vec::new())
}

fn drag_ended(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let DragEnd { accepted } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.drag_ended(accepted, &runtime.host);
        Ok(Vec::new())
    })
}

fn save_panel(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let PanelRequest { panel_id } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let saved = runtime.module.save_panel(&panel_id, &runtime.host);
        saved.map(|()| Vec::new()).map_err(handler_error)
    })
}

fn standard_command(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let PanelCommand { panel_id, command } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        module.standard_command(&panel_id, command, host);
        Ok(Vec::new())
    })
}

fn panel_closed(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let PanelRequest { panel_id } = decode_known(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        // With its fonts and what widgets remember. A copy with the same ID starts afresh.
        runtime.panels.remove(&panel_id);
        runtime.module.panel_closed(&panel_id, &runtime.host);
        Ok(Vec::new())
    })
}

fn closing(_handle: &PluginHandle, _request: &[u8]) -> Result<Vec<u8>, PluginError> {
    with_runtime(|runtime| {
        runtime.module.closing(&runtime.host);
        Ok(Vec::new())
    })
}

fn save_state(_handle: &PluginHandle, _request: &[u8]) -> Result<Vec<u8>, PluginError> {
    with_runtime(|runtime| Ok(runtime.module.save_state()))
}

fn restore_state(_handle: &PluginHandle, state: &[u8]) -> Result<Vec<u8>, PluginError> {
    with_runtime(|runtime| {
        let restored = runtime.module.restore_state(state);
        restored.map(|()| Vec::new()).map_err(handler_error)
    })
}
