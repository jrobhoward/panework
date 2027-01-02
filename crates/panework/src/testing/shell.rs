//! What stands in for the shell. It answers the module's calls by the same rules, and keeps what the module has done.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::c_void;
use std::iter;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, ThreadId};

use pw_abi::commands::{AvailableCommands, CLOSE_PANEL, ClosePanel, SET_AVAILABLE};
use pw_abi::message::{
    Answer, AnswerResult, DragStart, PanelState, Request, ServiceCall, ServiceRequest,
};
use pw_abi::{
    ABI_VERSION, Canvas, HostApi, Sink, commands, decode, dialogs, menus, status, status_line,
};
use pw_manifest::{Command, ModuleManifest, PanelInfo};
use pw_rules::{
    ContextMenus, Dialogs, Drawing, Outcome, PanelStates, Provider, Requests, Selected, StatusLine,
    over, read_drag, shell_services,
};

use crate::ServiceError;
use crate::reply::Ticket;

/// Stands in for a service.
pub(super) type Service = Box<dyn FnMut(crate::Request)>;

/// The rules know modules by an index. This is the one that is tested.
pub(super) const MODULE: usize = 0;
/// All the others, which the test plays.
pub(super) const OTHERS: usize = 1;

/// The part that any thread can use.
struct Bell {
    test_thread: ThreadId,
    /// Whether the module has asked to be drawn since the last look.
    woken: AtomicBool,
    /// How often there was a reason to draw all panels.
    redraws: AtomicU64,
}

/// `HostApi::ctx` points to one of these. They are never freed, since threads of the module can outlive the test.
#[repr(C)]
pub(super) struct Shell {
    /// The first field, so that other threads can get at it without touching the rest.
    bell: Bell,
    pub(super) manifest: ModuleManifest,
    services: RefCell<HashMap<String, Service>>,
    pub(super) requests: Requests,
    /// Requests of the module that nobody has answered yet.
    pub(super) unanswered: RefCell<Vec<Request>>,
    /// What the module has answered to requests of the test.
    pub(super) given: RefCell<BTreeMap<u64, AnswerResult>>,
    pub(super) panel_states: PanelStates,
    pub(super) dialogs: Dialogs,
    pub(super) status_line: StatusLine,
    pub(super) selected: Selected,
    pub(super) context_menus: ContextMenus,
    /// Services of the module that it says have changed.
    pub(super) changed: RefCell<BTreeSet<String>>,
    /// Commands of other modules, and the ones that the module has run.
    pub(super) known_commands: RefCell<BTreeSet<String>>,
    pub(super) commands_run: RefCell<Vec<String>>,
    /// Panels to show, in the order of the calls.
    to_show: RefCell<Vec<String>>,
    to_close: RefCell<Vec<String>>,
    /// The panel that the module is drawing.
    pub(super) drawing: RefCell<Option<Drawing>>,
    /// Whether it accepts what is dragged over that panel.
    pub(super) accepts: Cell<bool>,
    /// What it drags out of a panel.
    pub(super) drag: RefCell<Option<DragStart>>,
    /// A stand-in of the test has panicked. That goes on in the test once the module has returned.
    panic: RefCell<Option<Box<dyn Any + Send>>>,
}

impl Shell {
    pub(super) fn new(manifest: ModuleManifest) -> &'static Self {
        Box::leak(Box::new(Self {
            bell: Bell {
                test_thread: thread::current().id(),
                // The shell wakes such a module once it is loaded.
                woken: AtomicBool::new(manifest.start),
                redraws: AtomicU64::new(0),
            },
            manifest,
            services: RefCell::default(),
            requests: Requests::default(),
            unanswered: RefCell::default(),
            given: RefCell::default(),
            panel_states: PanelStates::default(),
            dialogs: Dialogs::default(),
            status_line: StatusLine::default(),
            selected: Selected::default(),
            context_menus: ContextMenus::default(),
            changed: RefCell::default(),
            known_commands: RefCell::default(),
            commands_run: RefCell::default(),
            to_show: RefCell::default(),
            to_close: RefCell::default(),
            drawing: RefCell::default(),
            accepts: Cell::new(false),
            drag: RefCell::default(),
            panic: RefCell::default(),
        }))
    }

    pub(super) fn table(&'static self) -> HostApi {
        HostApi {
            size: HostApi::SIZE,
            abi: ABI_VERSION,
            ctx: std::ptr::from_ref(self).cast_mut().cast(),
            call_service,
            run_command,
            request_repaint,
            service_changed,
            set_selection,
            start_drag,
            accept_drop,
            canvas,
            open_panel,
            show_panel,
            set_panel,
            request_service,
            answer,
        }
    }

    /// Goes on with the panic of a stand-in, if there was one.
    pub(super) fn check(&self) {
        let panic = self.panic.take();
        if let Some(panic) = panic {
            std::panic::resume_unwind(panic);
        }
    }

    /// Something has happened that can change what the panels show.
    pub(super) fn request_redraw(&self) {
        self.bell.redraws.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn redraws(&self) -> u64 {
        self.bell.redraws.load(Ordering::Acquire)
    }

    pub(super) fn take_woken(&self) -> bool {
        self.bell.woken.swap(false, Ordering::AcqRel)
    }

    pub(super) fn take_panels_to_show(&self) -> Vec<String> {
        self.to_show.take()
    }

    pub(super) fn take_panels_to_close(&self) -> Vec<String> {
        self.to_close.take()
    }

    pub(super) fn requires(&self, service: &str) -> bool {
        let mut requires = self.manifest.requires.iter();
        requires.any(|required| required.service == service)
    }

    pub(super) fn provides(&self, service: &str) -> bool {
        let mut provides = self.manifest.provides.iter();
        provides.any(|provided| provided.service == service)
    }

    pub(super) fn command(&self, command_id: &str) -> Option<&Command> {
        let mut commands = self.manifest.contributes.commands.iter();
        commands.find(|command| command.id == command_id)
    }

    /// Whether everything is selected that a command needs.
    pub(super) fn has_needs(&self, command: &Command) -> bool {
        let needs = command.needs.as_ref();
        needs.is_none_or(|kind| self.selected.has(kind))
    }

    /// The panel in the manifest that has this ID, or whose copy has it.
    pub(super) fn panel(&self, panel_id: &str) -> Option<&PanelInfo> {
        let mut panels = self.manifest.contributes.panels.iter();
        panels.find(|panel| panel.describes(panel_id))
    }

    pub(super) fn has_page(&self, page_id: &str) -> bool {
        let contributes = &self.manifest.contributes;
        let settings = contributes.settings.iter().map(|page| &page.id);
        let mut pages = settings.chain(contributes.properties.iter().map(|page| &page.id));
        pages.any(|id| id == page_id)
    }

    pub(super) fn serve(&self, service: &str, answer: Service) {
        self.services
            .borrow_mut()
            .insert(service.to_owned(), answer);
    }

    /// Asks the stand-in of the test. Without one, the request is refused.
    fn ask(&self, request: crate::Request) {
        let name = request.service().to_owned();
        // Taken out, since it can do anything.
        let service = self.services.borrow_mut().remove(&name);
        if let Some(mut service) = service {
            service(request);
            self.services.borrow_mut().entry(name).or_insert(service);
        }
    }

    /// Passes the requests of the module on to the stand-ins. The others go on waiting.
    pub(super) fn ask_later(&'static self) {
        let mut requests = self.unanswered.take();
        requests.extend(self.requests.take_new().into_iter().map(|(_, new)| new));
        for request in requests {
            if !self.services.borrow().contains_key(&request.call.service) {
                self.unanswered.borrow_mut().push(request);
                continue;
            }
            let Request { id, call } = request;
            let ticket = Ticket::new(move |answer| self.finish(id, answer));
            self.ask(crate::Request::patient(call, ticket));
        }
    }

    /// Keeps an answer for the module.
    pub(super) fn finish(&self, id: u64, answer: Result<Vec<u8>, ServiceError>) {
        let result = match answer {
            Ok(answer) => AnswerResult::Done(answer),
            Err(error) => AnswerResult::Failed(error.to_string()),
        };
        self.requests.finish(Answer { id, result });
    }

    fn find_service(&self, request: Option<&[u8]>) -> Result<ServiceCall, i32> {
        let request = request.ok_or(status::INTERNAL)?;
        let request: ServiceRequest = decode(request).map_err(|_| status::INTERNAL)?;
        let call = request.from_module(&self.manifest.id);
        if !self.requires(&call.service) {
            return Err(status::NOT_FOUND);
        }
        Ok(call)
    }

    fn call_service(&self, request: Option<&[u8]>) -> Result<Vec<u8>, i32> {
        let call = self.find_service(request)?;
        match call.service.as_str() {
            dialogs::SERVICE => Err(status::PROVIDER_FAILED),
            commands::SERVICE => self.call_commands(&call).map(|()| Vec::new()),
            menus::SERVICE => self.show_menu(&call).map(|()| Vec::new()),
            status_line::SERVICE => self.call_status(&call).map(|()| Vec::new()),
            // Without a stand-in, the service looks as if its module had failed.
            _ => {
                let (request, slot) = crate::Request::waiting(call);
                self.ask(request);
                slot.take().map_err(|_| status::PROVIDER_FAILED)
            }
        }
    }

    fn call_status(&self, call: &ServiceCall) -> Result<(), i32> {
        let id = &self.manifest.id;
        let result = self
            .status_line
            .call(MODULE, id, &call.method, &call.payload);
        if let Outcome::Ended(task) = result.map_err(|refusal| refusal.code)? {
            self.requests.finish(over(task, false));
        }
        Ok(())
    }

    fn request_service(&self, request: Option<&[u8]>) -> Result<u64, i32> {
        let call = self.find_service(request)?;
        let is_shell = shell_services()
            .iter()
            .any(|own| own.service == call.service);
        let provider = if is_shell {
            Provider::Shell
        } else {
            Provider::Module(OTHERS)
        };
        let id = self.requests.add(MODULE, provider);
        let id = id.ok_or(status::INTERNAL)?;
        let request = Request { id, call };
        if is_shell {
            self.ask_shell(&request);
        } else {
            self.requests.pass_on(OTHERS, request);
        }
        Ok(id)
    }

    fn ask_shell(&self, request: &Request) {
        let module = &self.manifest.id;
        let result = match request.call.service.as_str() {
            dialogs::SERVICE => self.dialogs.open(MODULE, module, request),
            status_line::SERVICE => self.status_line.start(MODULE, module, request),
            service => Err(format!("{service} has no method that answers later")),
        };
        if let Err(reason) = result {
            self.requests.fail(request.id, reason);
        }
    }

    fn answer(&self, answer: Option<&[u8]>) -> Result<(), i32> {
        let answer = answer.ok_or(status::INTERNAL)?;
        let answer: Answer = decode(answer).map_err(|_| status::INTERNAL)?;
        if !self.requests.answer(MODULE, answer) {
            return Err(status::NOT_FOUND);
        }
        Ok(())
    }

    fn run_command(&self, command_id: &str) -> Result<(), i32> {
        if let Some(command) = self.command(command_id) {
            // It is running, so it can't run another one of its own.
            return Err(if self.has_needs(command) {
                status::BUSY
            } else {
                status::NOT_SELECTED
            });
        }
        if !self.known_commands.borrow().contains(command_id) {
            return Err(status::NOT_FOUND);
        }
        self.commands_run.borrow_mut().push(command_id.to_owned());
        Ok(())
    }

    fn service_changed(&self, service: &str) -> Result<(), i32> {
        if !self.provides(service) {
            return Err(status::NOT_FOUND);
        }
        self.changed.borrow_mut().insert(service.to_owned());
        Ok(())
    }

    fn set_selection(&self, selection: Option<&[u8]>) -> Result<(), i32> {
        let selection = selection.ok_or(status::INTERNAL)?;
        self.select(MODULE, selection)
    }

    /// Selects something in the module, or in another one.
    pub(super) fn select(&self, module: usize, selection: &[u8]) -> Result<(), i32> {
        let result = self.selected.set(module, selection);
        if result.map_err(|_| status::INTERNAL)? {
            self.context_menus.close();
        }
        Ok(())
    }

    fn show_menu(&self, call: &ServiceCall) -> Result<(), i32> {
        let drawing = self.drawing.borrow().clone();
        // The commands of other modules are not known here.
        let manifests = iter::once(&self.manifest);
        let menus = &self.context_menus;
        let result = menus.call(MODULE, call, drawing, &self.selected, manifests);
        result.map(drop).map_err(|refusal| refusal.code)
    }

    fn start_drag(&self, drag: Option<&[u8]>) -> Result<(), i32> {
        let new = read_drag(drag.ok_or(status::INTERNAL)?).map_err(|_| status::INTERNAL)?;
        if self.drawing.borrow().is_none() {
            return Err(status::NOT_FOUND);
        }
        let mut drag = self.drag.borrow_mut();
        if drag.is_some() {
            return Err(status::BUSY);
        }
        *drag = Some(new);
        Ok(())
    }

    fn accept_drop(&self) -> Result<(), i32> {
        if self.drawing.borrow().is_none() {
            return Err(status::NOT_FOUND);
        }
        self.accepts.set(true);
        Ok(())
    }

    fn call_commands(&self, call: &ServiceCall) -> Result<(), i32> {
        if call.method == CLOSE_PANEL {
            let close = decode(&call.payload).map_err(|_| status::PROVIDER_FAILED)?;
            let ClosePanel { panel_id } = close;
            self.check_panel(&panel_id)?;
            self.to_close.borrow_mut().push(panel_id);
            return Ok(());
        }
        if call.method != SET_AVAILABLE {
            return Err(status::PROVIDER_FAILED);
        }
        let available = decode(&call.payload).map_err(|_| status::PROVIDER_FAILED)?;
        let AvailableCommands { panel_id, commands } = available;
        self.check_panel(&panel_id)?;
        self.panel_states.set_commands(&panel_id, &commands);
        Ok(())
    }

    /// Whether it is a panel of the module. A copy has to be open.
    fn check_panel(&self, panel_id: &str) -> Result<(), i32> {
        let panel = self.panel(panel_id).ok_or(status::NOT_FOUND)?;
        if panel.many && !self.panel_states.contains(panel_id) {
            return Err(status::NOT_FOUND);
        }
        Ok(())
    }

    fn open_panel(&self, id: &str) -> Result<String, i32> {
        let mut panels = self.manifest.contributes.panels.iter();
        let panel = panels.find(|panel| panel.many && panel.id == id);
        let copy = self.panel_states.open(panel.ok_or(status::NOT_FOUND)?);
        let copy = copy.ok_or(status::INTERNAL)?;
        self.to_show.borrow_mut().push(copy.clone());
        Ok(copy)
    }

    fn show_panel(&self, panel_id: &str) -> Result<(), i32> {
        if !self.has_page(panel_id) {
            self.check_panel(panel_id)?;
        }
        self.to_show.borrow_mut().push(panel_id.to_owned());
        Ok(())
    }

    fn set_panel(&self, state: Option<&[u8]>) -> Result<(), i32> {
        let state = decode(state.ok_or(status::INTERNAL)?).map_err(|_| status::INTERNAL)?;
        let PanelState {
            panel_id,
            title,
            modified,
        } = state;
        self.check_panel(&panel_id)?;
        self.panel_states.set(&panel_id, &title, modified);
        Ok(())
    }
}

/// # Safety
///
/// `ctx` must be null or come from [`Shell::table`].
unsafe fn with_shell(ctx: *mut c_void, body: impl FnOnce(&Shell) -> Result<(), i32>) -> i32 {
    // SAFETY: the caller guarantees that a pointer that is not null comes from a `&'static Shell`, which begins with
    // the bell. All threads may share that.
    let Some(bell) = (unsafe { ctx.cast::<Bell>().as_ref() }) else {
        return status::INTERNAL;
    };
    if thread::current().id() != bell.test_thread {
        return status::WRONG_THREAD;
    }
    // SAFETY: as above. The rest is only used on this thread, which was checked.
    let shell = unsafe { &*ctx.cast::<Shell>() };
    match catch_unwind(AssertUnwindSafe(|| body(shell))) {
        Ok(Ok(())) => status::OK,
        Ok(Err(code)) => code,
        Err(panic) => {
            // Only the first one is of interest.
            shell.panic.borrow_mut().get_or_insert(panic);
            status::PROVIDER_FAILED
        }
    }
}

/// # Safety
///
/// If `data` is not null, it must point to `len` bytes that stay unchanged for `'a`.
unsafe fn bytes<'a>(data: *const u8, len: usize) -> Option<&'a [u8]> {
    if data.is_null() || isize::try_from(len).is_err() {
        return None;
    }
    // SAFETY: not null and not too long, checked above. The caller guarantees the rest.
    Some(unsafe { slice::from_raw_parts(data, len) })
}

/// # Safety
///
/// As for [`bytes`].
unsafe fn text<'a>(data: *const u8, len: usize) -> Result<&'a str, i32> {
    // SAFETY: passed on from the caller.
    let text = unsafe { bytes(data, len) }.ok_or(status::INTERNAL)?;
    str::from_utf8(text).map_err(|_| status::INTERNAL)
}

/// # Safety
///
/// As described in [`HostApi::call_service`].
unsafe extern "C" fn call_service(
    ctx: *mut c_void,
    request: *const u8,
    len: usize,
    sink: Sink,
    sink_ctx: *mut c_void,
) -> i32 {
    // SAFETY: the caller keeps the request unchanged until this function returns.
    let request = unsafe { bytes(request, len) };
    let body = |shell: &Shell| {
        let response = shell.call_service(request)?;
        // SAFETY: the caller guarantees that the sink takes this context. The response lives until after the call.
        unsafe { sink(sink_ctx, response.as_ptr(), response.len()) };
        Ok(())
    };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, body) }
}

/// # Safety
///
/// As described in [`HostApi::request_repaint`].
unsafe extern "C" fn request_repaint(ctx: *mut c_void) {
    // SAFETY: the pointer comes from a `&'static Shell`, which begins with the bell. All threads may share that.
    if let Some(bell) = unsafe { ctx.cast::<Bell>().as_ref() } {
        bell.woken.store(true, Ordering::Release);
        bell.redraws.fetch_add(1, Ordering::AcqRel);
    }
}

/// # Safety
///
/// As described in [`HostApi::open_panel`].
unsafe extern "C" fn open_panel(
    ctx: *mut c_void,
    id: *const u8,
    len: usize,
    sink: Sink,
    sink_ctx: *mut c_void,
) -> i32 {
    // SAFETY: the caller keeps the ID unchanged until this function returns.
    let id = unsafe { text(id, len) };
    let body = |shell: &Shell| {
        let copy = shell.open_panel(id?)?;
        // SAFETY: the caller guarantees that the sink takes this context. The ID lives until after the call.
        unsafe { sink(sink_ctx, copy.as_ptr(), copy.len()) };
        Ok(())
    };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, body) }
}

/// # Safety
///
/// As described in [`HostApi::show_panel`].
unsafe extern "C" fn show_panel(ctx: *mut c_void, id: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the ID unchanged until this function returns.
    let id = unsafe { text(id, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.show_panel(id?)) }
}

/// # Safety
///
/// As described in [`HostApi::set_panel`].
unsafe extern "C" fn set_panel(ctx: *mut c_void, state: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let state = unsafe { bytes(state, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.set_panel(state)) }
}

/// # Safety
///
/// As described in [`HostApi::request_service`].
unsafe extern "C" fn request_service(
    ctx: *mut c_void,
    request: *const u8,
    len: usize,
    id: *mut u64,
) -> i32 {
    // SAFETY: the caller keeps the request unchanged until this function returns.
    let request = unsafe { bytes(request, len) }.filter(|_| !id.is_null());
    let body = |shell: &Shell| {
        let new = shell.request_service(request)?;
        // SAFETY: not null, since there would be no request then. The caller guarantees that it can be written to.
        unsafe { id.write_unaligned(new) };
        Ok(())
    };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, body) }
}

/// There is no GPU in these tests.
unsafe extern "C" fn canvas(
    _ctx: *mut c_void,
    _id: u64,
    _width: u32,
    _height: u32,
    _canvas: *mut Canvas,
) -> i32 {
    status::UNAVAILABLE
}

/// # Safety
///
/// As described in [`HostApi::run_command`].
unsafe extern "C" fn run_command(ctx: *mut c_void, id: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let id = unsafe { text(id, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.run_command(id?)) }
}

/// # Safety
///
/// As described in [`HostApi::service_changed`].
unsafe extern "C" fn service_changed(ctx: *mut c_void, service: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let service = unsafe { text(service, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.service_changed(service?)) }
}

/// # Safety
///
/// As described in [`HostApi::set_selection`].
unsafe extern "C" fn set_selection(ctx: *mut c_void, selection: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let selection = unsafe { bytes(selection, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.set_selection(selection)) }
}

/// # Safety
///
/// As described in [`HostApi::start_drag`].
unsafe extern "C" fn start_drag(ctx: *mut c_void, drag: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let drag = unsafe { bytes(drag, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.start_drag(drag)) }
}

/// # Safety
///
/// As described in [`HostApi::answer`].
unsafe extern "C" fn answer(ctx: *mut c_void, answer: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let answer = unsafe { bytes(answer, len) };
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, |shell| shell.answer(answer)) }
}

/// # Safety
///
/// As described in [`HostApi::accept_drop`].
unsafe extern "C" fn accept_drop(ctx: *mut c_void) -> i32 {
    // SAFETY: passed on from the caller.
    unsafe { with_shell(ctx, Shell::accept_drop) }
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod shell_tests;
