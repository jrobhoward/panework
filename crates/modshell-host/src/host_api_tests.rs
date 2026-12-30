#![allow(non_snake_case)]

use std::ptr;

use super::*;
use crate::Trust;

fn table() -> HostApi {
    Box::leak(Box::new(HostContext::new(Context::default(), None))).table()
}

#[test]
fn run_command____other_thread____is_refused() {
    let api = table();
    // Pointers can't move to other threads by themselves.
    let ctx = api.ctx as usize;

    let code = thread::spawn(move || {
        // SAFETY: the context lives until the process exits, and `id` is not read.
        unsafe { (api.run_command)(ctx as *mut c_void, ptr::null(), 0) }
    });

    assert_eq!(code.join().unwrap(), status::WRONG_THREAD);
}

#[test]
fn run_command____no_catalogue____is_not_found() {
    let api = table();

    // SAFETY: the context is valid, and `id` is not read.
    let code = unsafe { (api.run_command)(api.ctx, ptr::null(), 0) };

    assert_eq!(code, status::NOT_FOUND);
}

#[test]
fn run_command____null_context____is_an_error() {
    // SAFETY: a null context is allowed.
    let code = unsafe { run_command(ptr::null_mut(), ptr::null(), 0) };

    assert_eq!(code, status::INTERNAL);
}

#[test]
fn canvas____nowhere_to_put_it____is_an_error() {
    let registry = Registry::new(Context::default(), Trust::Anyone, None, vec![], vec![]);
    let caller = Caller {
        registry: registry.id,
        module: 0,
    };
    let context: &'static HostContext =
        Box::leak(Box::new(HostContext::new(Context::default(), Some(caller))));
    let api = context.table();
    // From a module that knows a smaller struct.
    let mut older = [CANVAS_SIZE - 1, 7];

    // SAFETY: the context is valid. Null is allowed, and of `older` only the size is read.
    let codes = unsafe {
        [
            (api.canvas)(api.ctx, 1, 10, 10, ptr::null_mut()),
            (api.canvas)(api.ctx, 1, 10, 10, older.as_mut_ptr().cast()),
        ]
    };

    assert_eq!(codes, [status::INTERNAL; 2]);
    assert_eq!(older[1], 7);
}

#[test]
fn panel_functions____null_or_not_text____are_refused() {
    let registry = Registry::new(Context::default(), Trust::Anyone, None, vec![], vec![]);
    let caller = Caller {
        registry: registry.id,
        module: 0,
    };
    let context: &'static HostContext =
        Box::leak(Box::new(HostContext::new(Context::default(), Some(caller))));
    let api = context.table();
    unsafe extern "C" fn no_answer(_ctx: *mut c_void, _data: *const u8, _len: usize) {
        panic!("there is nothing to answer");
    }
    let no_text = [0xff_u8];

    // SAFETY: the context is valid. Null is allowed, and `no_text` has one byte.
    let codes = unsafe {
        [
            (api.open_panel)(api.ctx, ptr::null(), 1, no_answer, ptr::null_mut()),
            (api.open_panel)(api.ctx, no_text.as_ptr(), 1, no_answer, ptr::null_mut()),
            (api.show_panel)(api.ctx, ptr::null(), 1),
            (api.show_panel)(api.ctx, no_text.as_ptr(), 1),
            (api.set_panel)(api.ctx, ptr::null(), 1),
        ]
    };

    assert_eq!(codes, [status::INTERNAL; 5]);
}

#[test]
fn request_functions____null____are_refused() {
    let registry = Registry::new(Context::default(), Trust::Anyone, None, vec![], vec![]);
    let caller = Caller {
        registry: registry.id,
        module: 0,
    };
    let context: &'static HostContext =
        Box::leak(Box::new(HostContext::new(Context::default(), Some(caller))));
    let api = context.table();
    let mut id = 0;

    // SAFETY: the context is valid. Null is allowed, and `id` can be written to.
    let codes = unsafe {
        [
            (api.request_service)(api.ctx, ptr::null(), 1, &raw mut id),
            (api.request_service)(api.ctx, [0_u8].as_ptr(), 1, ptr::null_mut()),
            (api.answer)(api.ctx, ptr::null(), 1),
        ]
    };

    assert_eq!(codes, [status::INTERNAL; 3]);
}

#[test]
fn request_repaint____called_by_module____reaches_egui() {
    let context: &'static HostContext =
        Box::leak(Box::new(HostContext::new(Context::default(), None)));
    // Let egui settle, since it asks for frames of its own at first.
    for _ in 0..3 {
        let output = context.egui.run_ui(egui::RawInput::default(), |_ui| {});
        output.drop_without_applying_deltas();
    }
    assert!(!context.egui.has_requested_repaint());
    let api = context.table();

    // SAFETY: the context is valid.
    unsafe { (api.request_repaint)(api.ctx) };

    assert!(context.egui.has_requested_repaint());
}
