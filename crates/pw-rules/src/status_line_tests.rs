#![allow(non_snake_case)]

use proptest::collection::vec;
use proptest::prelude::{any, proptest};
use pw_abi::message::ServiceCall;
use rstest::rstest;
use serde::Serialize;

use super::*;

/// Module 0 is `a`, and module 1 is `b`.
fn call(
    status: &StatusLine,
    module: usize,
    method: &str,
    request: &impl Serialize,
) -> Result<Outcome, Refusal> {
    let payload = encode(request).unwrap();
    status.call(module, ["a", "b"][module], method, &payload)
}

fn start(status: &StatusLine, module: usize, id: u64, can_cancel: bool) -> Result<(), String> {
    let new = NewTask {
        title: "a\ntask".to_owned(),
        can_cancel,
    };
    status.start(
        module,
        ["a", "b"][module],
        &request(id, START_TASK, encode(&new).unwrap()),
    )
}

fn request(id: u64, method: &str, payload: Vec<u8>) -> Request {
    let call = ServiceCall {
        caller: "a".to_owned(),
        service: SERVICE.to_owned(),
        method: method.to_owned(),
        payload,
    };
    Request { id, call }
}

fn update(id: u64, progress: Option<f32>) -> TaskUpdate {
    TaskUpdate {
        id,
        text: "1 of 2".to_owned(),
        progress,
    }
}

fn notice(level: NoticeLevel, text: &str) -> NewNotice {
    NewNotice {
        level,
        text: text.to_owned(),
    }
}

fn task_ids(status: &StatusLine) -> Vec<u64> {
    status.tasks().iter().map(|task| task.id).collect()
}

#[test]
fn set_text____several_modules____last_one_wins_and_only_it_can_clear() {
    let status = StatusLine::default();
    let set = |module, text: &str| call(&status, module, SET_TEXT, &text).unwrap();

    assert_eq!(set(0, "one\nline"), Outcome::Changed);
    assert_eq!(set(1, " second "), Outcome::Changed);
    assert_eq!(set(1, "second"), Outcome::Unchanged);
    assert_eq!(set(0, ""), Outcome::Unchanged);
    assert_eq!(status.text().as_deref(), Some("second"));

    assert_eq!(set(1, "\n"), Outcome::Changed);
    assert_eq!(status.text(), None);
}

#[test]
fn notify____same_again____is_shown_once() {
    let status = StatusLine::default();
    let notify = |module, level, text| call(&status, module, NOTIFY, &notice(level, text)).unwrap();

    assert_eq!(notify(0, NoticeLevel::Info, "x\ny"), Outcome::Changed);
    assert_eq!(notify(0, NoticeLevel::Info, "x\ny"), Outcome::Unchanged);
    assert_eq!(notify(0, NoticeLevel::Warning, "x\ny"), Outcome::Changed);
    assert_eq!(notify(1, NoticeLevel::Info, "x\ny"), Outcome::Changed);
    status.close_notice(1);

    let notices = status.notices();
    let left: Vec<_> = notices.iter().map(|n| (n.id, n.module.as_str())).collect();
    assert_eq!(left, [(2, "a"), (3, "b")]);
    // It was closed, so it is news again.
    assert_eq!(notify(0, NoticeLevel::Info, "x\ny"), Outcome::Changed);
}

#[test]
fn notify____in_every_frame____stops_at_the_limit_of_each_module() {
    let status = StatusLine::default();
    let notify = |module, number: usize| {
        let notice = notice(NoticeLevel::Info, &number.to_string());
        call(&status, module, NOTIFY, &notice)
    };

    let accepted = (0..100).filter(|&number| notify(0, number).is_ok());

    assert_eq!(accepted.count(), MAX_OPEN);
    assert!(notify(1, 0).is_ok());
}

#[test]
fn start____in_every_frame____stops_at_the_limit_of_each_module() {
    let status = StatusLine::default();

    let accepted = (0..100).filter(|&id| start(&status, 0, id, true).is_ok());

    assert_eq!(accepted.count(), MAX_OPEN);
    assert_eq!(start(&status, 1, 100, true), Ok(()));
}

#[rstest]
#[case::half(Some(0.5), Some(0.5))]
#[case::unknown(None, None)]
#[case::too_much(Some(7.0), Some(1.0))]
#[case::negative(Some(-1.0), Some(0.0))]
#[case::no_number(Some(f32::NAN), None)]
#[case::infinite(Some(f32::INFINITY), None)]
fn update____any_progress____can_be_shown(
    #[case] progress: Option<f32>,
    #[case] expected: Option<f32>,
) {
    let status = StatusLine::default();
    start(&status, 0, 1, true).unwrap();

    let first = call(&status, 0, UPDATE_TASK, &update(1, progress));
    let second = call(&status, 0, UPDATE_TASK, &update(1, progress));

    assert_eq!(first, Ok(Outcome::Changed));
    assert_eq!(second, Ok(Outcome::Unchanged));
    let task = &status.tasks()[0];
    assert_eq!(
        (task.title.as_str(), task.text.as_str()),
        ("atask", "1 of 2")
    );
    assert_eq!(task.progress, expected);
}

#[test]
fn tasks____of_another_module____are_out_of_reach() {
    let status = StatusLine::default();
    start(&status, 0, 1, true).unwrap();

    let updated = call(&status, 1, UPDATE_TASK, &update(1, None));
    let ended = call(&status, 1, END_TASK, &1_u64);

    assert_eq!(updated.unwrap_err().code, status::NOT_FOUND);
    assert_eq!(ended.unwrap_err().code, status::NOT_FOUND);
    assert_eq!(task_ids(&status), [1]);
    assert_eq!(call(&status, 0, END_TASK, &1_u64), Ok(Outcome::Ended(1)));
    assert_eq!(
        call(&status, 0, END_TASK, &1_u64).unwrap_err().code,
        status::NOT_FOUND
    );
}

#[test]
fn cancel____task____is_answered_once_and_stays_until_it_ends() {
    let status = StatusLine::default();
    start(&status, 0, 1, true).unwrap();
    start(&status, 0, 2, false).unwrap();

    assert_eq!(status.cancel(1), Some(over(1, true)));
    assert_eq!(status.cancel(1), None);
    assert_eq!(status.cancel(2), None);
    assert_eq!(status.cancel(3), None);

    let cancelled: Vec<bool> = status.tasks().iter().map(|task| task.cancelled).collect();
    assert_eq!(cancelled, [true, false]);
    // For example "Cleaning up".
    assert_eq!(
        call(&status, 0, UPDATE_TASK, &update(1, None)),
        Ok(Outcome::Changed)
    );
    assert_eq!(call(&status, 0, END_TASK, &1_u64), Ok(Outcome::Ended(1)));
}

#[test]
fn module_failed____text_and_tasks____vanish_but_not_its_notifications() {
    let status = StatusLine::default();
    start(&status, 0, 1, true).unwrap();
    start(&status, 1, 2, true).unwrap();
    call(&status, 0, SET_TEXT, &"text").unwrap();
    call(&status, 0, NOTIFY, &notice(NoticeLevel::Warning, "x")).unwrap();

    assert!(status.module_failed(0));
    assert!(!status.module_failed(0));

    assert_eq!(task_ids(&status), [2]);
    assert_eq!(status.text(), None);
    assert_eq!(status.notices().len(), 1);
    assert_eq!(status.cancel(1), None);
}

#[rstest]
#[case::method("other", vec![], "no method shell.status/other")]
#[case::answers_later(START_TASK, vec![], "only answers later")]
#[case::unreadable(UPDATE_TASK, vec![0xff], "can't be read")]
#[case::empty_notice(NOTIFY, vec![0, 1, b' '], "needs a text")]
fn call____not_possible____says_why(
    #[case] method: &str,
    #[case] payload: Vec<u8>,
    #[case] expected: &str,
) {
    let error = StatusLine::default().call(0, "a", method, &payload);

    let error = error.unwrap_err();
    assert_eq!(error.code, status::PROVIDER_FAILED);
    assert!(error.reason.contains(expected), "{}", error.reason);
}

#[test]
fn start____not_a_task____says_why() {
    let status = StatusLine::default();

    let method = status.start(0, "a", &request(1, SET_TEXT, vec![0]));
    let payload = status.start(0, "a", &request(1, START_TASK, vec![9]));

    let expected = "no method shell.status/set_text that answers later";
    assert_eq!(method, Err(expected.to_owned()));
    assert!(payload.unwrap_err().contains("can't be read"));
    assert_eq!(task_ids(&status), [0_u64; 0]);
}

proptest! {
    #[test]
    fn call____arbitrary_bytes____never_panics(
        method in "set_text|notify|start_task|update_task|end_task",
        payload in vec(any::<u8>(), 0..512),
    ) {
        let status = StatusLine::default();
        start(&status, 0, 1, true).unwrap();

        let _ = status.call(0, "a", &method, &payload);
        let _ = status.start(0, "a", &request(2, &method, payload));

        assert!(!status.text().is_some_and(|text| text.contains('\n')));
    }
}
