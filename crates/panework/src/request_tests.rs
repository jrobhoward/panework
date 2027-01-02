#![allow(non_snake_case)]

use proptest::prelude::*;
use pw_abi::message::{Answer, AnswerResult};
use pw_abi::status;
use rstest::rstest;

use super::*;
use crate::host::host_tests::{ANSWERS, host};

const SHOUT: Method<String, String> = Method::new("test.words", "shout");
const COUNT: Method<u32, String> = Method::new("test.words", "count");

fn call(service: &str, method: &str, payload: &[u8]) -> ServiceCall {
    ServiceCall {
        caller: "test.caller".to_owned(),
        service: service.to_owned(),
        method: method.to_owned(),
        payload: payload.to_owned(),
    }
}

/// Answers it in both ways, and returns what the caller gets. It is the same for both.
fn ask(call: &ServiceCall, serve: impl Fn(Request)) -> Result<String, String> {
    let mut code = status::OK;
    let ticket = host(&mut code).ticket(1);

    serve(Request::patient(call.clone(), ticket));
    let (request, slot) = Request::waiting(call.clone());
    serve(request);

    let later = match ANSWERS.take().as_slice() {
        [Answer { id: 1, result }] => result.clone(),
        answers => panic!("there should be one answer: {answers:?}"),
    };
    let later = match later {
        AnswerResult::Done(answer) => Ok(answer),
        AnswerResult::Failed(reason) => Err(reason),
    };
    assert_eq!(slot.take().map_err(|error| error.to_string()), later);
    later.map(|answer| String::from_utf8(answer).unwrap())
}

fn shout(words: String) -> Result<String, ServiceError> {
    if words.is_empty() {
        return Err(ServiceError::new("there are no words"));
    }
    Ok(words.to_uppercase())
}

#[rstest]
#[case::answer("shout", b"hey", Ok("HEY"))]
#[case::error("shout", b"", Err("there are no words"))]
#[case::other_method("count", &[3], Ok("3"))]
#[case::not_readable("shout", &[0xff], Err("the data can't be read"))]
#[case::no_such_method("sing", b"", Err("no method test.words/sing"))]
fn answer____call_or_request____gets_the_same(
    #[case] method: &str,
    #[case] request: &[u8],
    #[case] expected: Result<&str, &str>,
) {
    let answer = ask(&call("test.words", method, request), |request| {
        request
            .answer(SHOUT, shout)
            .answer(COUNT, |count| Ok(count.to_string()));
    });

    let expected = expected.map(str::to_owned).map_err(str::to_owned);
    assert_eq!(answer, expected);
}

#[test]
fn caller____call_or_request____is_known_until_it_is_taken() {
    let answer = ask(&call("test.words", "shout", b"hey"), |request| {
        let caller = request.caller().to_owned();

        let rest = request.answer(SHOUT, |words| Ok(format!("{words} {caller}")));

        assert_eq!(rest.caller(), "");
    });

    assert_eq!(answer, Ok("hey test.caller".to_owned()));
}

#[test]
fn answer____same_method_of_another_service____is_refused() {
    let answer = ask(&call("test.other", "shout", b"hey"), |request| {
        request.answer(SHOUT, shout);
    });

    assert_eq!(answer, Err("no method test.other/shout".to_owned()));
}

#[test]
fn answer____method_named_twice____only_the_first_one_counts() {
    let answer = ask(&call("test.words", "shout", b"hey"), |request| {
        request
            .answer(SHOUT, shout)
            .answer(SHOUT, |_| panic!("it has an answer already"))
            .later(SHOUT, |_, _| panic!("it has an answer already"));
    });

    assert_eq!(answer, Ok("HEY".to_owned()));
}

#[test]
fn later____request____is_answered_when_the_reply_is() {
    let mut code = status::OK;
    let ticket = host(&mut code).ticket(1);
    let mut kept = None;

    let request = Request::patient(call("test.words", "shout", b"hey"), ticket);
    request.later(SHOUT, |words, reply| kept = Some((words, reply)));
    assert_eq!(ANSWERS.take(), []);
    let (words, reply) = kept.unwrap();
    reply.send(shout(words));

    let result = AnswerResult::Done(b"HEY".to_vec());
    assert_eq!(ANSWERS.take(), [Answer { id: 1, result }]);
}

/// Otherwise the shell would stand still until the answer is there.
#[test]
fn later____call____is_refused_with_a_hint() {
    let (request, slot) = Request::waiting(call("test.words", "shout", b"hey"));

    request.later(SHOUT, |_, _| panic!("nobody can wait for it"));

    let reason = "test.words/shout takes time, and can only be requested";
    assert_eq!(slot.take(), Err(ServiceError::new(reason)));
}

#[test]
fn later____request_that_can_not_be_read____is_refused() {
    let mut code = status::OK;
    let ticket = host(&mut code).ticket(1);

    let request = Request::patient(call("test.words", "shout", &[0xff]), ticket);
    request.later(SHOUT, |_, _| panic!("there are no words"));

    let result = AnswerResult::Failed("the data can't be read".to_owned());
    assert_eq!(ANSWERS.take(), [Answer { id: 1, result }]);
}

/// A caller that waits can't get an answer from a module that has returned.
#[test]
fn slot____module_keeps_the_request____has_an_error() {
    let (request, slot) = Request::waiting(call("test.words", "shout", b"hey"));

    let answer = slot.take();
    request.answer(SHOUT, shout);

    assert_eq!(answer, Err(ServiceError::new("the service gave no answer")));
}

proptest! {
    #[test]
    fn answer____arbitrary_call____gets_one_answer(service: String, method: String, payload: Vec<u8>) {
        let _ = ask(&call(&service, &method, &payload), |request| {
            request.answer(SHOUT, shout).answer(COUNT, |count| Ok(count.to_string()));
        });
        let _ = ask(&call("test.words", "count", &payload), |request| {
            request.answer(COUNT, |count| Ok(count.to_string()));
        });
    }
}
