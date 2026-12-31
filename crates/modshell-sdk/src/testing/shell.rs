//! What stands in for the shell. It answers the module's calls by the same rules, and keeps what the module has done.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, ThreadId};

use modshell_abi::commands::{AvailableCommands, SET_AVAILABLE, StandardCommand};
use modshell_abi::message::{Answer, AnswerResult, PanelState, Request, ServiceRequest};
use modshell_abi::{ABI_VERSION, Canvas, HostApi, Sink, commands, decode, status};
use modshell_manifest::{ModuleManifest, PanelInfo};

use crate::ServiceError;

/// Answers calls to a service: the method and the request.
pub(super) type Service = Box<dyn FnMut(&str, &[u8]) -> Result<Vec<u8>, ServiceError>>;

/// How many copies of a panel can be open, as in the shell.
const MAX_COPIES: u32 = 100;

/// The part that any thread can use.
pub(super) struct Bell {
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
    last_id: Cell<u64>,
    /// Requests of the module that wait for an answer.
    pub(super) waiting: RefCell<Vec<Request>>,
    /// Answers that the module has not got yet.
    answers: RefCell<Vec<Answer>>,
    /// The panels that the module or the test has opened, and what the module says of them.
    pub(super) panels: RefCell<BTreeMap<String, About>>,
    /// Panels to show, in the order of the calls.
    to_show: RefCell<Vec<String>>,
    /// A stand-in of the test has panicked. That goes on in the test once the module has returned.
    panic: RefCell<Option<Box<dyn Any + Send>>>,
}

/// What a module has said about one of its panels.
#[derive(Debug, Clone, Default)]
pub(super) struct About {
    pub(super) title: String,
    pub(super) modified: bool,
    pub(super) commands: Vec<StandardCommand>,
}

impl Shell {
    pub(super) fn new(manifest: ModuleManifest) -> &'static Self {
        Box::leak(Box::new(Self {
            bell: Bell {
                test_thread: thread::current().id(),
                woken: AtomicBool::new(false),
                redraws: AtomicU64::new(0),
            },
            manifest,
            services: RefCell::default(),
            last_id: Cell::new(0),
            waiting: RefCell::default(),
            answers: RefCell::default(),
            panels: RefCell::default(),
            to_show: RefCell::default(),
            panic: RefCell::default(),
        }))
    }

    pub(super) fn table(&'static self) -> HostApi {
        HostApi {
            size: HostApi::SIZE,
            abi: ABI_VERSION,
            ctx: std::ptr::from_ref(self).cast_mut().cast(),
            call_service,
            run_command: unavailable,
            request_repaint,
            service_changed: unavailable,
            set_selection: unavailable,
            start_drag: unavailable,
            accept_drop,
            canvas,
            open_panel,
            show_panel,
            set_panel,
            request_service,
            answer: unavailable,
        }
    }

    /// Goes on with the panic of a stand-in, if there was one.
    pub(super) fn check(&self) {
        if let Some(panic) = self.panic.take() {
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

    pub(super) fn take_answers(&self) -> Vec<Answer> {
        self.answers.take()
    }

    pub(super) fn take_panels_to_show(&self) -> Vec<String> {
        self.to_show.take()
    }

    pub(super) fn requires(&self, service: &str) -> bool {
        let mut requires = self.manifest.requires.iter();
        requires.any(|required| required.service == service)
    }

    /// The panel in the manifest that has this ID, or whose copy has it.
    pub(super) fn panel(&self, panel_id: &str) -> Option<&PanelInfo> {
        let mut panels = self.manifest.contributes.panels.iter();
        panels.find(|panel| panel.describes(panel_id))
    }

    pub(super) fn has_page(&self, page_id: &str) -> bool {
        let mut pages = self.manifest.contributes.settings.iter();
        pages.any(|page| page.id == page_id)
    }

    pub(super) fn serve(&self, service: &str, answer: Service) {
        self.services
            .borrow_mut()
            .insert(service.to_owned(), answer);
    }

    /// Asks the stand-in of the test. `None` if there is none.
    fn ask(&self, call: &ServiceRequest) -> Option<Result<Vec<u8>, ServiceError>> {
        // Taken out, since it can do anything.
        let mut service = self.services.borrow_mut().remove(&call.service)?;
        let answer = service(&call.method, &call.payload);
        let mut services = self.services.borrow_mut();
        services.entry(call.service.clone()).or_insert(service);
        Some(answer)
    }

    /// Passes the requests of the module on to the stand-ins. The others go on waiting.
    pub(super) fn ask_later(&self) {
        for Request { id, call } in self.waiting.take() {
            match self.ask(&call) {
                Some(answer) => self.finish(id, answer),
                None => self.waiting.borrow_mut().push(Request { id, call }),
            }
        }
    }

    /// Keeps an answer for the module.
    pub(super) fn finish(&self, id: u64, answer: Result<Vec<u8>, ServiceError>) {
        let result = match answer {
            Ok(answer) => AnswerResult::Done(answer),
            Err(error) => AnswerResult::Failed(error.to_string()),
        };
        self.answers.borrow_mut().push(Answer { id, result });
    }

    fn find_service(&self, request: Option<&[u8]>) -> Result<ServiceRequest, i32> {
        let request = request.ok_or(status::INTERNAL)?;
        let call: ServiceRequest = decode(request).map_err(|_| status::INTERNAL)?;
        if !self.requires(&call.service) {
            return Err(status::NOT_FOUND);
        }
        Ok(call)
    }

    fn call_service(&self, request: Option<&[u8]>) -> Result<Vec<u8>, i32> {
        let call = self.find_service(request)?;
        if call.service == commands::SERVICE {
            return self.set_commands(&call).map(|()| Vec::new());
        }
        // Without a stand-in, the service looks as if its module had failed.
        let answer = self.ask(&call).ok_or(status::PROVIDER_FAILED)?;
        answer.map_err(|_| status::PROVIDER_FAILED)
    }

    fn request_service(&self, request: Option<&[u8]>) -> Result<u64, i32> {
        let call = self.find_service(request)?;
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        self.waiting.borrow_mut().push(Request { id, call });
        Ok(id)
    }

    fn set_commands(&self, call: &ServiceRequest) -> Result<(), i32> {
        if call.method != SET_AVAILABLE {
            return Err(status::PROVIDER_FAILED);
        }
        let available: Result<AvailableCommands, _> = decode(&call.payload);
        let AvailableCommands { panel_id, commands } =
            available.map_err(|_| status::PROVIDER_FAILED)?;
        self.about(&panel_id, |about| about.commands = commands)
    }

    /// Changes what is known of a panel of the module. A copy has to be open.
    fn about(&self, panel_id: &str, change: impl FnOnce(&mut About)) -> Result<(), i32> {
        let panel = self.panel(panel_id).ok_or(status::NOT_FOUND)?;
        let mut panels = self.panels.borrow_mut();
        if panel.many && !panels.contains_key(panel_id) {
            return Err(status::NOT_FOUND);
        }
        change(panels.entry(panel_id.to_owned()).or_default());
        Ok(())
    }

    fn open_panel(&self, id: &str) -> Result<String, i32> {
        let mut panels = self.manifest.contributes.panels.iter();
        let panel = panels.find(|panel| panel.many && panel.id == id);
        let panel = panel.ok_or(status::NOT_FOUND)?;
        let mut open = self.panels.borrow_mut();
        let mut ids = (1..=MAX_COPIES).map(|number| panel.copy_id(number));
        let copy = ids.find(|id| !open.contains_key(id));
        let copy = copy.ok_or(status::INTERNAL)?;
        open.insert(copy.clone(), About::default());
        self.to_show.borrow_mut().push(copy.clone());
        Ok(copy)
    }

    fn show_panel(&self, panel_id: &str) -> Result<(), i32> {
        if !self.has_page(panel_id) {
            self.about(panel_id, |_| {})?;
        }
        self.to_show.borrow_mut().push(panel_id.to_owned());
        Ok(())
    }

    fn set_panel(&self, state: Option<&[u8]>) -> Result<(), i32> {
        let state = state.ok_or(status::INTERNAL)?;
        let state: PanelState = decode(state).map_err(|_| status::INTERNAL)?;
        self.about(&state.panel_id, |about| {
            about.title = state.title;
            about.modified = state.modified;
        })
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

/// For what the harness can't do yet.
unsafe extern "C" fn unavailable(_ctx: *mut c_void, _data: *const u8, _len: usize) -> i32 {
    status::UNAVAILABLE
}

/// Nothing is ever dragged over a panel yet.
unsafe extern "C" fn accept_drop(_ctx: *mut c_void) -> i32 {
    status::NOT_FOUND
}
