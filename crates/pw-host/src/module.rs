use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use egui::Context;
use pw_abi::commands::{PanelCommand, StandardCommand};
use pw_abi::message::{
    Answer, CommandRequest, Drag, DragEnd, OpenFile, Opened, PanelRequest, Request, ServiceCall,
    ServiceChange,
};
use pw_abi::{FrameIn, FrameOut, decode, decode_known, encode, message};
use rustbridge_consumer::{
    ConsumerResult, LifecycleState, LogCallbackFn, LogLevel, NativePlugin, NativePluginLoader,
    PluginConfig,
};
use tracing::{debug, error, info, trace, warn};

use crate::host_api::{Caller, HostContext};
use crate::registry::Registry;
use crate::{HostError, Trust};

/// A loaded module. Clones refer to the same one.
///
/// It stays loaded until the process exits, even when all clones are gone.
#[derive(Debug, Clone)]
pub struct Module {
    // The `Rc` also keeps the type on the UI thread.
    name: Rc<str>,
    plugin: &'static NativePlugin,
    /// Whether a call is running. Modules can call each other, and so reach one that is waiting.
    busy: Rc<Cell<bool>>,
    context: &'static HostContext,
    /// How many panels there are.
    panels: Rc<Cell<usize>>,
}

/// Marks a module as busy for as long as it lives.
struct Running<'a>(&'a Cell<bool>);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl Module {
    /// Loads a module library and hands it the host functions. Call it on the UI thread.
    ///
    /// The system maps a library file only once per process, so loading the same file twice fails.
    ///
    /// # Errors
    ///
    /// Returns [`HostError::Load`] if the library can't be opened, is not a module, or refuses to
    /// start.
    pub fn load(path: &Path, ctx: &Context) -> Result<Self, HostError> {
        let name = path.file_stem().unwrap_or(path.as_os_str());
        let context = HostContext::new(ctx.clone(), None);
        Self::start(path, &name.to_string_lossy(), context, |config, log| {
            NativePluginLoader::load_with_config(path, config, Some(log))
        })
    }

    /// Unpacks a module's library from its bundle and loads it, like [`Module::load`]. The bundle's
    /// signature and checksums are checked again, since it may have changed since it was found.
    pub(crate) fn load_bundle(
        path: &Path,
        name: &str,
        trust: &Trust,
        ctx: &Context,
        caller: Caller,
    ) -> Result<Self, HostError> {
        let context = HostContext::new(ctx.clone(), Some(caller));
        Self::start(path, name, context, |config, log| {
            NativePluginLoader::load_bundle_with_config(path, config, Some(log), trust.check())
        })
    }

    fn start(
        path: &Path,
        name: &str,
        context: HostContext,
        load: impl FnOnce(&PluginConfig, LogCallbackFn) -> ConsumerResult<NativePlugin>,
    ) -> Result<Self, HostError> {
        let load_error = |reason: String| HostError::Load {
            path: path.to_owned(),
            reason,
        };
        let start = Instant::now();
        // Frames don't use the module's async runtime, so one thread is enough.
        let config = PluginConfig::default().with_worker_threads(1);
        let plugin =
            load(&config, log_callback(name)).map_err(|error| load_error(error.to_string()))?;
        // Leaked on purpose: dropping it would unload code that threads may still be running.
        let plugin: &'static NativePlugin = Box::leak(Box::new(plugin));
        // Leaked too, since the module may use it for as long as its code is loaded.
        let context: &'static HostContext = Box::leak(Box::new(context));
        plugin
            .call_raw(message::ATTACH, context.table().as_bytes())
            .map_err(|error| load_error(error.to_string()))?;
        info!(module = %name, elapsed = ?start.elapsed(), "loaded module");
        Ok(Self {
            name: name.into(),
            plugin,
            busy: Rc::default(),
            context,
            panels: Rc::default(),
        })
    }

    /// The module's ID, or the name of the library file if it was loaded without a bundle.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn add_panel(&self) {
        self.panels.set(self.panels.get() + 1);
    }

    pub(crate) fn remove_panel(&self) {
        self.panels.set(self.panels.get().saturating_sub(1));
    }

    /// The registry and the index of the module in it, unless it was loaded without a catalogue.
    pub(crate) fn registry(&self) -> Option<(Rc<Registry>, usize)> {
        self.context.registry()
    }

    pub(crate) fn has_other_panels(&self) -> bool {
        self.panels.get() > 1
    }

    /// Has all panels drawn again. Returns the value of [`Module::redraws`] from before.
    pub(crate) fn request_redraw(&self) -> u64 {
        self.context.request_redraw()
    }

    /// Changes whenever the panels have to be drawn again.
    pub(crate) fn redraws(&self) -> u64 {
        self.context.redraws()
    }

    pub(crate) fn frame(&self, input: &FrameIn) -> Result<FrameOut, HostError> {
        let request = encode(input).map_err(|error| self.error(error))?;
        let response = self.call(message::FRAME, &request)?;
        decode(&response).map_err(|error| self.error(error))
    }

    pub(crate) fn command(&self, command_id: &str) -> Result<(), HostError> {
        let request = CommandRequest {
            command_id: command_id.to_owned(),
        };
        let request = encode(&request).map_err(|error| self.error(error))?;
        self.change(message::COMMAND, &request).map(drop)
    }

    pub(crate) fn service(&self, call: &ServiceCall) -> Result<Vec<u8>, HostError> {
        let call = encode(call).map_err(|error| self.error(error))?;
        self.change(message::SERVICE, &call)
    }

    /// Passes on a request that the module can answer later.
    pub(crate) fn request(&self, request: &Request) -> Result<(), HostError> {
        let request = encode(request).map_err(|error| self.error(error))?;
        self.change(message::REQUEST, &request).map(drop)
    }

    /// Brings the answer to a request of this module.
    pub(crate) fn answer(&self, answer: &Answer) -> Result<(), HostError> {
        let answer = encode(answer).map_err(|error| self.error(error))?;
        self.change(message::ANSWER, &answer).map(drop)
    }

    /// Has the module told that it was woken, as if it had asked for a repaint.
    pub(crate) fn wake(&self) {
        self.context.wake();
    }

    /// Whether the module has asked for a repaint since the last time.
    pub(crate) fn take_woken(&self) -> bool {
        self.context.take_woken()
    }

    /// Tells the module that it has asked for a repaint.
    pub(crate) fn woken(&self) -> Result<(), HostError> {
        self.change(message::WOKEN, &[]).map(drop)
    }

    pub(crate) fn service_changed(&self, service: &str) -> Result<(), HostError> {
        let change = ServiceChange {
            service: service.to_owned(),
        };
        let request = encode(&change).map_err(|error| self.error(error))?;
        self.change(message::SERVICE_CHANGED, &request).map(drop)
    }

    /// `selection` is an encoded `Selection`.
    pub(crate) fn selection_changed(&self, selection: &[u8]) -> Result<(), HostError> {
        self.change(message::SELECTION_CHANGED, selection).map(drop)
    }

    /// Tells the module what is over the panel that it draws next. One that doesn't know this message accepts
    /// nothing.
    pub(crate) fn drag(&self, drag: &Drag) -> Result<(), HostError> {
        let request = encode(drag).map_err(|error| self.error(error))?;
        self.call(message::DRAG, &request).map(drop)
    }

    pub(crate) fn drag_ended(&self, accepted: bool) -> Result<(), HostError> {
        let request = encode(&DragEnd { accepted }).map_err(|error| self.error(error))?;
        self.change(message::DRAG_ENDED, &request).map(drop)
    }

    /// Has the module save the changes in a panel.
    pub(crate) fn save_panel(&self, panel_id: &str) -> Result<(), HostError> {
        self.panel_message(message::SAVE_PANEL, panel_id)
    }

    /// Has a panel do a standard command.
    pub(crate) fn standard_command(
        &self,
        panel_id: &str,
        command: StandardCommand,
    ) -> Result<(), HostError> {
        let request = PanelCommand {
            panel_id: panel_id.to_owned(),
            command,
        };
        let request = encode(&request).map_err(|error| self.error(error))?;
        self.change(message::STANDARD_COMMAND, &request).map(drop)
    }

    /// Has the module open a file. Returns why it did not do that, if it says so.
    pub(crate) fn open_file(&self, path: String) -> Result<Option<String>, HostError> {
        let request = encode(&OpenFile { path }).map_err(|error| self.error(error))?;
        let response = self.change(message::OPEN_FILE, &request)?;
        let Opened { refused } = decode_known(&response).map_err(|error| self.error(error))?;
        Ok(refused)
    }

    /// Tells the module that a copy of a panel is gone.
    pub(crate) fn panel_closed(&self, panel_id: &str) -> Result<(), HostError> {
        self.panel_message(message::PANEL_CLOSED, panel_id)
    }

    fn panel_message(&self, message_id: u32, panel_id: &str) -> Result<(), HostError> {
        let request = PanelRequest {
            panel_id: panel_id.to_owned(),
        };
        let request = encode(&request).map_err(|error| self.error(error))?;
        self.change(message_id, &request).map(drop)
    }

    /// Tells the module that the shell closes.
    pub(crate) fn closing(&self) -> Result<(), HostError> {
        self.call(message::CLOSING, &[]).map(drop)
    }

    pub(crate) fn save_state(&self) -> Result<Vec<u8>, HostError> {
        self.call(message::SAVE_STATE, &[])
    }

    pub(crate) fn restore_state(&self, state: &[u8]) -> Result<(), HostError> {
        self.change(message::RESTORE_STATE, state).map(drop)
    }

    /// Whether the module panicked. It refuses all calls from then on.
    pub(crate) fn has_failed(&self) -> bool {
        self.plugin.state() == LifecycleState::Failed
    }

    /// Like [`Module::call`], for messages after which the panels may show something else.
    fn change(&self, message_id: u32, request: &[u8]) -> Result<Vec<u8>, HostError> {
        let result = self.call(message_id, request);
        self.request_redraw();
        result
    }

    fn call(&self, message_id: u32, request: &[u8]) -> Result<Vec<u8>, HostError> {
        if self.busy.replace(true) {
            return Err(HostError::Busy(self.name.to_string()));
        }
        let _running = Running(&self.busy);
        let response = self.plugin.call_raw(message_id, request);
        response.map_err(|error| {
            if self.has_failed() {
                // Each panel finds out, and says so, when it is drawn.
                self.request_redraw();
            }
            self.error(error)
        })
    }

    pub(crate) fn error(&self, reason: impl ToString) -> HostError {
        HostError::Call {
            module: self.name.to_string(),
            reason: reason.to_string(),
        }
    }
}

/// Passes the module's log messages on, with its name.
#[allow(
    clippy::cognitive_complexity,
    reason = "one line per level, but on Linux the macros expand to more than the limit"
)]
fn log_callback(name: &str) -> LogCallbackFn {
    let module: Arc<str> = name.into();
    Arc::new(move |level, target, message| match level {
        LogLevel::Error => error!(%module, target, "{message}"),
        LogLevel::Warn => warn!(%module, target, "{message}"),
        LogLevel::Info => info!(%module, target, "{message}"),
        LogLevel::Debug => debug!(%module, target, "{message}"),
        _ => trace!(%module, target, "{message}"),
    })
}
