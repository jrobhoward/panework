#![allow(non_snake_case)]

use modshell_abi::message::{Answer, AnswerResult};
use modshell_abi::status;

use super::*;
use crate::host::host_tests::{ANSWERS, host};
use crate::{UiModule, egui};

fn failed(id: u64, reason: &str) -> Answer {
    let result = AnswerResult::Failed(reason.to_owned());
    Answer { id, result }
}

#[test]
fn send____answer_or_error____reaches_the_shell_once() {
    let mut code = status::OK;
    let host = host(&mut code);

    Reply::new(host.clone(), 1).send(Ok(b"yes".to_vec()));
    Reply::new(host, 2).send(Err(ServiceError::new("no")));

    let result = AnswerResult::Done(b"yes".to_vec());
    let expected = [Answer { id: 1, result }, failed(2, "no")];
    assert_eq!(ANSWERS.take(), expected);
}

#[test]
fn drop____not_sent____is_an_error_for_the_caller() {
    let mut code = status::OK;

    drop(Reply::new(host(&mut code), 1));

    assert_eq!(ANSWERS.take(), [failed(1, "the service gave no answer")]);
}

#[test]
fn request____module_answers_only_at_once____uses_that() {
    #[derive(Default)]
    struct Simple;

    impl UiModule for Simple {
        fn ui(&mut self, _panel_id: &str, _ui: &mut egui::Ui, _host: &Host) {}

        fn service(
            &mut self,
            service: &str,
            method: &str,
            request: &[u8],
            _host: &Host,
        ) -> Result<Vec<u8>, ServiceError> {
            Ok([service.as_bytes(), method.as_bytes(), request].concat())
        }
    }
    let mut code = status::OK;
    let host = host(&mut code);

    Simple.request("a", "b", b"c", Reply::new(host.clone(), 1), &host);

    let result = AnswerResult::Done(b"abc".to_vec());
    assert_eq!(ANSWERS.take(), [Answer { id: 1, result }]);
}
