use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;

use modshell_abi::commands::PanelCommand;
use modshell_abi::message::{
    Answer, AnswerResult, CommandRequest, Drag, DragEnd, PanelRequest, Request, Selection,
    SelectionItem, ServiceChange, ServiceRequest,
};
use modshell_abi::{FrameIn, HostApi, decode, encode, message};
use rustbridge::{
    Plugin, PluginContext, PluginError, PluginHandle, PluginResult, async_trait,
    register_binary_handler,
};

use crate::panel::PanelContext;
use crate::{
    Host, Reply, RequestId, SaveError, ServiceError, StandardCommand, StateError, UiModule, drag,
    egui,
};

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
impl<M: UiModule> Plugin for ModulePlugin<M> {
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

/// The part of [`UiModule`] that works without knowing the type.
trait DynModule {
    fn ui(&mut self, panel_id: &str, ui: &mut egui::Ui, host: &Host);
    fn command(&mut self, command_id: &str, host: &Host);
    fn service(
        &mut self,
        service: &str,
        method: &str,
        request: &[u8],
        host: &Host,
    ) -> Result<Vec<u8>, ServiceError>;
    fn request(&mut self, call: &ServiceRequest, reply: Reply, host: &Host);
    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, host: &Host);
    fn woken(&mut self, host: &Host);
    fn service_changed(&mut self, service: &str, host: &Host);
    fn selection_changed(&mut self, items: &[SelectionItem], host: &Host);
    fn drag_ended(&mut self, accepted: bool, host: &Host);
    fn save_panel(&mut self, panel_id: &str, host: &Host) -> Result<(), SaveError>;
    fn standard_command(&mut self, panel_id: &str, command: StandardCommand, host: &Host);
    fn panel_closed(&mut self, panel_id: &str, host: &Host);
    fn closing(&mut self, host: &Host);
    fn save_state(&mut self) -> Vec<u8>;
    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError>;
}

impl<M: UiModule> DynModule for M {
    fn ui(&mut self, panel_id: &str, ui: &mut egui::Ui, host: &Host) {
        UiModule::ui(self, panel_id, ui, host);
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        UiModule::command(self, command_id, host);
    }

    fn service(
        &mut self,
        service: &str,
        method: &str,
        request: &[u8],
        host: &Host,
    ) -> Result<Vec<u8>, ServiceError> {
        UiModule::service(self, service, method, request, host)
    }

    fn request(&mut self, call: &ServiceRequest, reply: Reply, host: &Host) {
        UiModule::request(
            self,
            &call.service,
            &call.method,
            &call.payload,
            reply,
            host,
        );
    }

    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, host: &Host) {
        UiModule::answered(self, id, answer, host);
    }

    fn woken(&mut self, host: &Host) {
        UiModule::woken(self, host);
    }

    fn service_changed(&mut self, service: &str, host: &Host) {
        UiModule::service_changed(self, service, host);
    }

    fn selection_changed(&mut self, items: &[SelectionItem], host: &Host) {
        UiModule::selection_changed(self, items, host);
    }

    fn drag_ended(&mut self, accepted: bool, host: &Host) {
        UiModule::drag_ended(self, accepted, host);
    }

    fn save_panel(&mut self, panel_id: &str, host: &Host) -> Result<(), SaveError> {
        UiModule::save_panel(self, panel_id, host)
    }

    fn standard_command(&mut self, panel_id: &str, command: StandardCommand, host: &Host) {
        UiModule::standard_command(self, panel_id, command, host);
    }

    fn panel_closed(&mut self, panel_id: &str, host: &Host) {
        UiModule::panel_closed(self, panel_id, host);
    }

    fn closing(&mut self, host: &Host) {
        UiModule::closing(self, host);
    }

    fn save_state(&mut self) -> Vec<u8> {
        UiModule::save_state(self)
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        UiModule::restore_state(self, state)
    }
}

struct Runtime {
    module: Box<dyn DynModule>,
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

fn attach<M: UiModule>(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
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
    let input: FrameIn = decode(request).map_err(handler_error)?;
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
    let CommandRequest { command_id } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.command(&command_id, &runtime.host);
        Ok(Vec::new())
    })
}

fn service(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let ServiceRequest {
        service,
        method,
        payload,
    } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        let response = module.service(&service, &method, &payload, host);
        response.map_err(handler_error)
    })
}

fn request_later(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let Request { id, call } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        module.request(&call, Reply::new(host.clone(), id), host);
        Ok(Vec::new())
    })
}

fn answered(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let Answer { id, result } = decode(request).map_err(handler_error)?;
    let answer = match result {
        AnswerResult::Done(answer) => Ok(answer),
        AnswerResult::Failed(reason) => Err(ServiceError::new(reason)),
    };
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        module.answered(RequestId(id), answer, host);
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
    let ServiceChange { service } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.service_changed(&service, &runtime.host);
        Ok(Vec::new())
    })
}

fn selection_changed(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let Selection { items } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.selection_changed(&items, &runtime.host);
        Ok(Vec::new())
    })
}

fn drag_over(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let drag: Drag = decode(request).map_err(handler_error)?;
    drag::set(Some(drag));
    Ok(Vec::new())
}

fn drag_ended(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let DragEnd { accepted } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        runtime.module.drag_ended(accepted, &runtime.host);
        Ok(Vec::new())
    })
}

fn save_panel(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let PanelRequest { panel_id } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let saved = runtime.module.save_panel(&panel_id, &runtime.host);
        saved.map(|()| Vec::new()).map_err(handler_error)
    })
}

fn standard_command(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let PanelCommand { panel_id, command } = decode(request).map_err(handler_error)?;
    with_runtime(|runtime| {
        let Runtime { module, host, .. } = runtime;
        module.standard_command(&panel_id, command, host);
        Ok(Vec::new())
    })
}

fn panel_closed(_handle: &PluginHandle, request: &[u8]) -> Result<Vec<u8>, PluginError> {
    let PanelRequest { panel_id } = decode(request).map_err(handler_error)?;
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
