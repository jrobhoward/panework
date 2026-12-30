#![allow(non_snake_case)]

use std::ptr;

use super::*;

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
