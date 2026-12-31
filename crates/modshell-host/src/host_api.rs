use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, ThreadId};

use egui::Context;
use modshell_abi::{ABI_VERSION, Canvas, HostApi, Sink, status};
use tracing::debug;

use crate::HostError;
use crate::canvas::SIZE as CANVAS_SIZE;
use crate::registry::{self, Registry};

/// What `HostApi::ctx` points to. One for each module.
#[derive(Debug)]
pub(crate) struct HostContext {
    egui: Context,
    /// Counts the reasons to draw the module's panels again.
    redraws: AtomicU64,
    /// Whether the module has asked for a repaint since it was last told so.
    woken: AtomicBool,
    ui_thread: ThreadId,
    /// `None` for a module that was loaded without a catalogue, and so can reach no others.
    caller: Option<Caller>,
}

/// Which module a call comes from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Caller {
    /// ID of the registry.
    pub(crate) registry: u64,
    /// Index of the module in it.
    pub(crate) module: usize,
}

impl HostContext {
    /// Call it on the UI thread.
    pub(crate) fn new(egui: Context, caller: Option<Caller>) -> Self {
        Self {
            egui,
            redraws: AtomicU64::new(0),
            woken: AtomicBool::new(false),
            ui_thread: thread::current().id(),
            caller,
        }
    }

    /// Has the module's panels drawn again, instead of reusing what they drew last. Can be called on any
    /// thread. Returns the count from before.
    pub(crate) fn request_redraw(&self) -> u64 {
        // Counted first, so that the frame this asks for can't miss it.
        let before = self.redraws.fetch_add(1, Ordering::AcqRel);
        self.egui.request_repaint();
        before
    }

    /// Notes that the module wants to be called. Can be called on any thread.
    pub(crate) fn wake(&self) {
        self.woken.store(true, Ordering::Release);
        self.request_redraw();
    }

    pub(crate) fn take_woken(&self) -> bool {
        self.woken.swap(false, Ordering::AcqRel)
    }

    /// The registry and the index of the module in it. `None` on other threads, since registries are kept
    /// for each thread.
    pub(crate) fn registry(&self) -> Option<(Rc<Registry>, usize)> {
        let caller = self.caller?;
        Some((registry::find(caller.registry)?, caller.module))
    }

    pub(crate) fn redraws(&self) -> u64 {
        self.redraws.load(Ordering::Acquire)
    }

    /// The table for one module. The context has to live until the process exits, as the module may
    /// use it from any thread at any time.
    pub(crate) fn table(&'static self) -> HostApi {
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
}

/// Runs the body of a host function with its context. A panic must not reach the module.
///
/// # Safety
///
/// `ctx` is null or comes from [`HostContext::table`].
unsafe fn with_context(ctx: *mut c_void, body: impl FnOnce(&HostContext) -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller guarantees that a pointer that is not null comes from a `&'static
        // HostContext`. It is only ever shared, never changed.
        match unsafe { ctx.cast::<HostContext>().as_ref() } {
            Some(context) => body(context),
            None => status::INTERNAL,
        }
    }))
    .unwrap_or(status::INTERNAL)
}

/// Runs `body` with the registry and the index of the calling module.
fn with_registry(context: &HostContext, body: impl FnOnce(&Registry, usize) -> i32) -> i32 {
    // First, since registries are kept for each thread.
    if thread::current().id() != context.ui_thread {
        return status::WRONG_THREAD;
    }
    match context.registry() {
        Some((registry, module)) => body(&registry, module),
        None => status::NOT_FOUND,
    }
}

/// The bytes at `data`, or `None` if they can't be a slice.
///
/// # Safety
///
/// Unless it is null, `data` points to `len` readable bytes that don't change during `'a`.
unsafe fn bytes<'a>(data: *const u8, len: usize) -> Option<&'a [u8]> {
    if data.is_null() || isize::try_from(len).is_err() {
        return None;
    }
    // SAFETY: not null and not too long, checked above. The caller guarantees the rest.
    Some(unsafe { slice::from_raw_parts(data, len) })
}

/// # Safety
///
/// `ctx` is the one from the module's table. `request` is null or points to `len` bytes. `sink` can be
/// called with `sink_ctx`.
unsafe extern "C" fn call_service(
    ctx: *mut c_void,
    request: *const u8,
    len: usize,
    sink: Sink,
    sink_ctx: *mut c_void,
) -> i32 {
    // SAFETY: the caller keeps the request unchanged until this function returns.
    let request = unsafe { bytes(request, len) };
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| {
            let Some(request) = request else {
                return status::INTERNAL;
            };
            match registry.call_service(module, request) {
                Ok(response) => {
                    // SAFETY: the caller guarantees that the sink takes this context. The response
                    // lives until after the call.
                    unsafe { sink(sink_ctx, response.as_ptr(), response.len()) };
                    status::OK
                }
                Err(code) => code,
            }
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `id` is null or points to `len` bytes.
unsafe extern "C" fn run_command(ctx: *mut c_void, id: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the ID unchanged until this function returns.
    let id = unsafe { bytes(id, len) }.and_then(|id| str::from_utf8(id).ok());
    let body = |context: &HostContext| {
        with_registry(context, |registry, _| {
            let Some(id) = id else {
                return status::INTERNAL;
            };
            let Err(error) = registry.run_command(id) else {
                return status::OK;
            };
            debug!("a module could not run the command {id}: {error}");
            match error {
                HostError::UnknownCommand(_) => status::NOT_FOUND,
                HostError::Busy(_) => status::BUSY,
                HostError::NotSelected { .. } => status::NOT_SELECTED,
                _ => status::PROVIDER_FAILED,
            }
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. Can be called on any thread.
unsafe extern "C" fn request_repaint(ctx: *mut c_void) {
    // SAFETY: passed on from the caller.
    unsafe {
        with_context(ctx, |context| {
            context.wake();
            status::OK
        })
    };
}

/// # Safety
///
/// `ctx` is the one from the module's table. `service` is null or points to `len` bytes.
unsafe extern "C" fn service_changed(ctx: *mut c_void, service: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the name unchanged until this function returns.
    let service = unsafe { bytes(service, len) }.and_then(|name| str::from_utf8(name).ok());
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| match service {
            Some(service) => registry.service_changed(module, service),
            None => status::INTERNAL,
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `selection` is null or points to `len` bytes.
unsafe extern "C" fn set_selection(ctx: *mut c_void, selection: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the selection unchanged until this function returns.
    let selection = unsafe { bytes(selection, len) };
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| match selection {
            Some(selection) => registry.set_selection(module, selection),
            None => status::INTERNAL,
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `drag` is null or points to `len` bytes.
unsafe extern "C" fn start_drag(ctx: *mut c_void, drag: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let drag = unsafe { bytes(drag, len) };
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| match drag {
            Some(drag) => registry.start_drag(module, drag),
            None => status::INTERNAL,
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table.
unsafe extern "C" fn accept_drop(ctx: *mut c_void) -> i32 {
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| registry.drags.accept(module))
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `canvas` is null or points to a `Canvas` that nothing else uses,
/// at least as large as its `size` says.
unsafe extern "C" fn canvas(
    ctx: *mut c_void,
    id: u64,
    width: u32,
    height: u32,
    canvas: *mut Canvas,
) -> i32 {
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| {
            // SAFETY: `size` comes first in all versions of the struct.
            if canvas.is_null() || unsafe { canvas.cast::<u32>().read() } < CANVAS_SIZE {
                return status::INTERNAL;
            }
            match registry.canvas(module, id, [width, height]) {
                Ok(found) => {
                    // SAFETY: it is not null and large enough, checked above. The caller guarantees the rest.
                    unsafe { canvas.write(found) };
                    status::OK
                }
                Err(code) => code,
            }
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `id` is null or points to `len` bytes. `sink` can be called with
/// `sink_ctx`.
unsafe extern "C" fn open_panel(
    ctx: *mut c_void,
    id: *const u8,
    len: usize,
    sink: Sink,
    sink_ctx: *mut c_void,
) -> i32 {
    // SAFETY: the caller keeps the ID unchanged until this function returns.
    let id = unsafe { bytes(id, len) }.and_then(|id| str::from_utf8(id).ok());
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| {
            let Some(id) = id else {
                return status::INTERNAL;
            };
            match registry.open_panel(module, id) {
                Ok(copy) => {
                    // SAFETY: the caller guarantees that the sink takes this context. The ID lives until
                    // after the call.
                    unsafe { sink(sink_ctx, copy.as_ptr(), copy.len()) };
                    status::OK
                }
                Err(code) => code,
            }
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `id` is null or points to `len` bytes.
unsafe extern "C" fn show_panel(ctx: *mut c_void, id: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the ID unchanged until this function returns.
    let id = unsafe { bytes(id, len) }.and_then(|id| str::from_utf8(id).ok());
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| match id {
            Some(id) => registry.show_panel(module, id),
            None => status::INTERNAL,
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `state` is null or points to `len` bytes.
unsafe extern "C" fn set_panel(ctx: *mut c_void, state: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let state = unsafe { bytes(state, len) };
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| match state {
            Some(state) => registry.set_panel(module, state),
            None => status::INTERNAL,
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `request` is null or points to `len` bytes. `id` is null or can be
/// written to.
unsafe extern "C" fn request_service(
    ctx: *mut c_void,
    request: *const u8,
    len: usize,
    id: *mut u64,
) -> i32 {
    // SAFETY: the caller keeps the request unchanged until this function returns.
    let request = unsafe { bytes(request, len) };
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| {
            let Some(request) = request.filter(|_| !id.is_null()) else {
                return status::INTERNAL;
            };
            match registry.request_service(module, request) {
                Ok(new) => {
                    // SAFETY: not null, checked above. The caller guarantees that it can be written to.
                    unsafe { id.write_unaligned(new) };
                    status::OK
                }
                Err(code) => code,
            }
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

/// # Safety
///
/// `ctx` is the one from the module's table. `answer` is null or points to `len` bytes.
unsafe extern "C" fn answer(ctx: *mut c_void, answer: *const u8, len: usize) -> i32 {
    // SAFETY: the caller keeps the bytes unchanged until this function returns.
    let answer = unsafe { bytes(answer, len) };
    let body = |context: &HostContext| {
        with_registry(context, |registry, module| match answer {
            Some(answer) => registry.answer(module, answer),
            None => status::INTERNAL,
        })
    };
    // SAFETY: passed on from the caller.
    unsafe { with_context(ctx, body) }
}

#[cfg(test)]
#[path = "host_api_tests.rs"]
mod host_api_tests;
