#![allow(non_snake_case)]

use pw_abi::message::ServiceRequest;
use pw_abi::status;

use super::*;
use crate::Answer;
use crate::host::host_tests::{REQUESTS, host};

#[test]
fn start_task____accepted____asks_the_shell() {
    let mut code = status::OK;

    let id = host(&mut code).start_task("a", true).unwrap();

    let task = NewTask {
        title: "a".to_owned(),
        can_cancel: true,
    };
    let expected = ServiceRequest {
        service: "shell.status".to_owned(),
        method: "start_task".to_owned(),
        payload: encode(&task).unwrap(),
    };
    assert_eq!(id, RequestId::new(7));
    assert_eq!(REQUESTS.take(), [expected]);
}

#[test]
fn calls____refused____return_the_reason() {
    let mut code = status::NOT_FOUND;
    let host = host(&mut code);

    assert_eq!(host.set_status("a"), Err(CallError::NotFound));
    assert_eq!(
        host.notify(NoticeLevel::Info, "a"),
        Err(CallError::NotFound)
    );
    assert_eq!(host.start_task("a", false), Err(CallError::NotFound));
    assert_eq!(
        host.update_task(RequestId::new(1), "a", None),
        Err(CallError::NotFound)
    );
    assert_eq!(host.end_task(RequestId::new(1)), Err(CallError::NotFound));
}

/// What the shell sends. See `StatusLine` in `pw-rules`.
#[test]
fn answers____as_the_shell_sends_them____can_be_read() {
    let mut code = status::OK;
    let task = host(&mut code).start_task("a", true).unwrap();

    for was_cancelled in [true, false] {
        let answer = Answer::new(7, Ok(encode(&was_cancelled).unwrap()));

        assert_eq!(answer.to(task), Some(Ok(was_cancelled)));
    }
}
