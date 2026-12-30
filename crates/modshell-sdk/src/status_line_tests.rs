#![allow(non_snake_case)]

use modshell_abi::message::ServiceRequest;
use modshell_abi::status;

use super::*;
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
    assert_eq!(id, RequestId(7));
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
        host.update_task(RequestId(1), "a", None),
        Err(CallError::NotFound)
    );
    assert_eq!(host.end_task(RequestId(1)), Err(CallError::NotFound));
}

#[test]
fn was_cancelled____each_answer____is_read() {
    let refused = ServiceError::new("no");

    assert_eq!(was_cancelled(Ok(vec![1])), Ok(true));
    assert_eq!(was_cancelled(Ok(vec![0])), Ok(false));
    assert_eq!(was_cancelled(Err(refused.clone())), Err(refused));
    assert!(was_cancelled(Ok(vec![7])).is_err());
}
