#![allow(non_snake_case)]

use super::*;

/// The answer to request 7.
fn answer(id: &u32) -> Option<&'static str> {
    (*id == 7).then_some("answer")
}

fn request(from: i64) -> ValuesRequest {
    ValuesRequest {
        tags: vec!["a".to_owned()],
        from,
        to: from + 10,
        points: 5,
    }
}

#[test]
fn needs____while_waiting____nothing_then_the_latest() {
    let mut fetch = Fetch::default();
    assert!(fetch.needs(&request(1)));
    fetch.asked(7, request(1));

    assert!(!fetch.needs(&request(2)));
    assert!(!fetch.needs(&request(3)));
    assert_eq!(fetch.answered(answer), Some((&request(1), "answer")));

    assert!(!fetch.needs(&request(1)));
    assert!(fetch.needs(&request(3)));
}

#[test]
fn answered____another_request____is_ignored() {
    let mut fetch = Fetch::default();
    fetch.asked(6, request(1));

    assert_eq!(fetch.answered(answer), None);

    assert!(fetch.is_waiting());
}

#[test]
fn failed____same_request____is_asked_again_only_after_a_restart() {
    let mut fetch = Fetch::<u32>::default();

    fetch.failed(request(1));

    assert!(!fetch.needs(&request(1)));
    assert!(fetch.needs(&request(2)));
    fetch.restart();
    assert!(fetch.needs(&request(1)));
}

#[test]
fn restart____while_waiting____asks_again_and_ignores_the_old_answer() {
    let mut fetch = Fetch::default();
    fetch.asked(7, request(1));

    fetch.restart();

    assert!(fetch.needs(&request(1)));
    assert_eq!(fetch.answered(answer), None);
}
