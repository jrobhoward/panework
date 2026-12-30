#![allow(non_snake_case)]

use super::*;

const CALLER: usize = 0;
const PROVIDER: usize = 1;
const ASKED: Provider = Provider::Module(PROVIDER);

fn call() -> ServiceRequest {
    ServiceRequest {
        service: "s".to_owned(),
        method: "m".to_owned(),
        payload: Vec::new(),
    }
}

fn done(id: u64) -> Answer {
    Answer {
        id,
        result: AnswerResult::Done(b"yes".to_vec()),
    }
}

#[test]
fn answer____twice____counts_once() {
    let requests = Requests::default();
    let id = requests.add(CALLER, ASKED, call()).unwrap();
    assert_eq!(requests.take_new().len(), 1);

    assert!(requests.answer(PROVIDER, done(id)));
    assert!(!requests.answer(PROVIDER, done(id)));

    assert_eq!(requests.take_answers(), [(CALLER, done(id))]);
    assert!(requests.take_answers().is_empty());
}

#[test]
fn answer____from_another_module____is_refused() {
    let requests = Requests::default();
    let id = requests.add(CALLER, ASKED, call()).unwrap();

    assert!(!requests.answer(2, done(id)));
    assert!(!requests.answer(CALLER, done(id)));
    assert!(!requests.answer(PROVIDER, done(id + 1)));

    assert!(requests.take_answers().is_empty());
}

#[test]
fn module_failed____caller____request_and_answer_are_dropped() {
    let requests = Requests::default();
    let id = requests.add(CALLER, ASKED, call()).unwrap();

    requests.module_failed(CALLER, "failed");

    assert!(requests.take_new().is_empty());
    assert!(!requests.answer(PROVIDER, done(id)));
    assert!(requests.take_answers().is_empty());
}

#[test]
fn module_failed____provider____callers_get_an_error() {
    let requests = Requests::default();
    let first = requests.add(CALLER, ASKED, call()).unwrap();
    let other = requests.add(CALLER, Provider::Module(2), call()).unwrap();

    requests.module_failed(PROVIDER, "failed");

    let answers = requests.take_answers();
    let failed = AnswerResult::Failed("failed".to_owned());
    assert_eq!(answers.len(), 1);
    assert_eq!((answers[0].1.id, &answers[0].1.result), (first, &failed));
    // The provider does not get what is answered already.
    let new: Vec<u64> = requests
        .take_new()
        .iter()
        .map(|new| new.request.id)
        .collect();
    assert_eq!(new, [other]);
}

#[test]
fn add____in_every_frame____stops_at_the_limit_of_each_module() {
    let requests = Requests::default();

    let added = (0..2000).filter(|_| requests.add(CALLER, ASKED, call()).is_some());

    assert_eq!(added.count(), MAX_WAITING);
    assert!(requests.add(2, ASKED, call()).is_some());
}

#[test]
fn finish____shell_provides_the_service____no_module_can_answer() {
    let requests = Requests::default();
    let id = requests.add(CALLER, Provider::Shell, call()).unwrap();

    assert!(!requests.answer(PROVIDER, done(id)));
    assert!(!requests.answer(CALLER, done(id)));
    requests.finish(done(id));

    assert_eq!(requests.take_answers(), [(CALLER, done(id))]);
}
