#![allow(non_snake_case)]

use std::cell::RefCell;
use std::ptr;

use pw_abi::{ABI_VERSION, Sink};
use pw_service::MessageError;
use serde::{Deserialize, Serialize};

use super::*;

/// Answers with the request, or with the status that `ctx` points to if that is not `OK`.
unsafe extern "C" fn echo(
    ctx: *mut c_void,
    request: *const u8,
    len: usize,
    sink: Sink,
    sink_ctx: *mut c_void,
) -> i32 {
    // SAFETY: the tests pass a pointer to a number.
    let code = unsafe { *ctx.cast::<i32>() };
    if code == status::OK {
        // SAFETY: passed on from the caller.
        unsafe { sink(sink_ctx, request, len) };
    }
    code
}

unsafe extern "C" fn no_command(ctx: *mut c_void, _id: *const u8, _len: usize) -> i32 {
    // SAFETY: the tests pass a pointer to a number.
    unsafe { *ctx.cast::<i32>() }
}

unsafe extern "C" fn no_change(ctx: *mut c_void, _data: *const u8, _len: usize) -> i32 {
    // SAFETY: the tests pass a pointer to a number.
    unsafe { *ctx.cast::<i32>() }
}

unsafe extern "C" fn no_drop(ctx: *mut c_void) -> i32 {
    // SAFETY: the tests pass a pointer to a number.
    unsafe { *ctx.cast::<i32>() }
}

unsafe extern "C" fn no_repaint(_ctx: *mut c_void) {}

unsafe extern "C" fn no_canvas(
    _ctx: *mut c_void,
    _id: u64,
    _width: u32,
    _height: u32,
    _canvas: *mut pw_abi::Canvas,
) -> i32 {
    status::UNAVAILABLE
}

/// What [`echo`] answers.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Echo {
    service: String,
    method: String,
    payload: Vec<u8>,
}

impl Message for Echo {}

const METHOD: Method<String, Echo> = Method::new("a", "b");

thread_local! {
    /// The answers that the shell got on this thread.
    pub(crate) static ANSWERS: RefCell<Vec<message::Answer>> = RefCell::default();
    /// The requests that the shell got on this thread.
    pub(crate) static REQUESTS: RefCell<Vec<ServiceRequest>> = RefCell::default();
}

unsafe extern "C" fn keep_answer(ctx: *mut c_void, answer: *const u8, len: usize) -> i32 {
    // SAFETY: the SDK passes a valid slice.
    let answer = unsafe { slice::from_raw_parts(answer, len) };
    let answer = pw_abi::decode(answer).unwrap();
    ANSWERS.with_borrow_mut(|answers| answers.push(answer));
    // SAFETY: the tests pass a pointer to a number.
    unsafe { *ctx.cast::<i32>() }
}

unsafe extern "C" fn number_7(
    ctx: *mut c_void,
    request: *const u8,
    len: usize,
    id: *mut u64,
) -> i32 {
    // SAFETY: the SDK passes a valid slice.
    let request = unsafe { slice::from_raw_parts(request, len) };
    let request = pw_abi::decode(request).unwrap();
    REQUESTS.with_borrow_mut(|requests| requests.push(request));
    // SAFETY: the tests pass a pointer to a number, and the SDK one that can be written to.
    unsafe {
        *id = 7;
        *ctx.cast::<i32>()
    }
}

pub(crate) fn host(code: &mut i32) -> Host {
    Host::new(HostApi {
        size: HostApi::SIZE,
        abi: ABI_VERSION,
        ctx: ptr::from_mut(code).cast(),
        call_service: echo,
        run_command: no_command,
        request_repaint: no_repaint,
        service_changed: no_change,
        set_selection: no_change,
        start_drag: no_change,
        accept_drop: no_drop,
        canvas: no_canvas,
        open_panel: echo,
        show_panel: no_command,
        set_panel: no_change,
        request_service: number_7,
        answer: keep_answer,
    })
}

#[test]
fn call_service____answered____has_the_types_of_the_method() {
    let mut code = status::OK;

    let answer = host(&mut code).call_service(METHOD, &"text".to_owned());

    let expected = Echo {
        service: "a".to_owned(),
        method: "b".to_owned(),
        payload: b"text".to_vec(),
    };
    assert_eq!(answer, Ok(expected));
}

#[test]
fn call_service____answer_of_another_type____is_an_error() {
    let mut code = status::OK;

    let answer = host(&mut code).call_service(Method::<(), bool>::new("a", "b"), &());

    assert_eq!(answer, Err(CallError::Message(MessageError::Unreadable)));
    let reason = answer.unwrap_err().to_string();
    assert_eq!(reason, "the data can't be read");
}

#[test]
fn calls____refused____return_the_reason() {
    let reasons = [
        (status::NOT_FOUND, CallError::NotFound),
        (status::BUSY, CallError::Busy),
        (status::WRONG_THREAD, CallError::Internal),
        (status::PROVIDER_FAILED, CallError::ProviderFailed),
        (status::INTERNAL, CallError::Internal),
        (status::NOT_SELECTED, CallError::NotSelected),
        (99, CallError::Internal),
    ];
    for (mut code, reason) in reasons {
        let host = host(&mut code);

        assert_eq!(host.call_service(METHOD, &String::new()), Err(reason));
        assert_eq!(host.run_command("a"), Err(reason));
        assert_eq!(host.service_changed("a"), Err(reason));
        assert_eq!(host.set_selection(&[]), Err(reason));
        assert_eq!(host.start_drag("a", &[]), Err(reason));
        assert_eq!(host.open_panel("a"), Err(reason));
        assert_eq!(host.show_panel("a"), Err(reason));
        assert_eq!(host.set_panel("a", "", true), Err(reason));
        assert_eq!(host.request_service(METHOD, &String::new()), Err(reason));
        assert_eq!(host.answer(1, Ok(Vec::new())), Err(reason));
    }
}

#[test]
fn open_panel____answered____returns_the_id_of_the_copy() {
    let mut code = status::OK;

    let copy = host(&mut code).open_panel("a#1");

    assert_eq!(copy.as_deref(), Ok("a#1"));
}

#[test]
fn request_service____accepted____returns_the_id_from_the_shell() {
    let mut code = status::OK;

    let id = host(&mut code).request_service(METHOD, &"text".to_owned());

    assert_eq!(id, Ok(RequestId::new(7)));
    assert_eq!(REQUESTS.take()[0].payload, b"text");
}
