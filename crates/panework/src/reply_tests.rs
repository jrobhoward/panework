#![allow(non_snake_case)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use pw_abi::message::{Answer, AnswerResult};
use pw_abi::status;

use super::*;
use crate::host::host_tests::{ANSWERS, host};

fn failed(id: u64, reason: &str) -> Answer {
    let result = AnswerResult::Failed(reason.to_owned());
    Answer { id, result }
}

fn done(id: u64, answer: &str) -> Answer {
    let result = AnswerResult::Done(answer.into());
    Answer { id, result }
}

#[test]
fn send____answer_or_error____reaches_the_shell_once() {
    let mut code = status::OK;
    let host = host(&mut code);
    let reply = |id| Reply::<String>::new(host.ticket(id));
    let encoded = Encoded::new(&"yes".to_owned()).unwrap();

    reply(1).send(Ok("yes".to_owned()));
    reply(2).send(Err(ServiceError::new("no")));
    reply(3).send_encoded(Ok(encoded));
    reply(4).send_encoded(Err(ServiceError::new("no")));

    let expected = [
        done(1, "yes"),
        failed(2, "no"),
        done(3, "yes"),
        failed(4, "no"),
    ];
    assert_eq!(ANSWERS.take(), expected);
}

#[test]
fn drop____not_sent____is_an_error_for_the_caller() {
    let mut code = status::OK;

    drop(Reply::<String>::new(host(&mut code).ticket(1)));

    assert_eq!(ANSWERS.take(), [failed(1, "the service gave no answer")]);
}

/// The shell knows that the module has failed, and says so to the caller.
#[test]
fn drop____by_a_panic____says_nothing() {
    let mut code = status::OK;
    let reply = Reply::<String>::new(host(&mut code).ticket(1));

    let result = catch_unwind(AssertUnwindSafe(|| {
        let _reply = reply;
        panic!("on purpose");
    }));

    assert!(result.is_err());
    assert_eq!(ANSWERS.take(), []);
}
