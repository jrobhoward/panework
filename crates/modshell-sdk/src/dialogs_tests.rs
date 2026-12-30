#![allow(non_snake_case)]

use modshell_abi::message::ServiceRequest;
use modshell_abi::status;

use super::*;
use crate::host::host_tests::{REQUESTS, host};

fn txt() -> Vec<FileFilter> {
    vec![FileFilter {
        name: "Text".to_owned(),
        extensions: vec!["txt".to_owned(), "md".to_owned()],
    }]
}

#[test]
fn requests____each_dialog____ask_the_shell() {
    let mut code = status::OK;
    let host = host(&mut code);
    let kinds: [(&str, &[&str]); 1] = [("Text", &["txt", "md"])];

    host.ask("a", "b", &["Yes", "No"]).unwrap();
    host.open_file("a", &kinds).unwrap();
    let id = host.save_file("a", "b.txt", &kinds).unwrap();

    assert_eq!(id, RequestId(7));
    let question = Question {
        title: "a".to_owned(),
        text: "b".to_owned(),
        buttons: vec!["Yes".to_owned(), "No".to_owned()],
    };
    let open = OpenFile {
        title: "a".to_owned(),
        filters: txt(),
    };
    let save = SaveFile {
        title: "a".to_owned(),
        file_name: "b.txt".to_owned(),
        filters: txt(),
    };
    let request = |method: &str, payload: Vec<u8>| ServiceRequest {
        service: "shell.dialogs".to_owned(),
        method: method.to_owned(),
        payload,
    };
    let expected = [
        request("ask", encode(&question).unwrap()),
        request("open_file", encode(&open).unwrap()),
        request("save_file", encode(&save).unwrap()),
    ];
    assert_eq!(REQUESTS.take(), expected);
}

#[test]
fn chosen_button____answered____returns_its_index() {
    let second = encode(&Some(1_u32)).unwrap();
    let nothing = encode(&None::<u32>).unwrap();

    assert_eq!(chosen_button(Ok(second)), Ok(Some(1)));
    assert_eq!(chosen_button(Ok(nothing)), Ok(None));
}

#[test]
fn chosen_file____answered____returns_its_path() {
    let path = encode(&Some("/a/é.txt".to_owned())).unwrap();
    let nothing = encode(&None::<String>).unwrap();

    assert_eq!(chosen_file(Ok(path)), Ok(Some("/a/é.txt".into())));
    assert_eq!(chosen_file(Ok(nothing)), Ok(None));
}

#[test]
fn chosen____not_shown_or_unreadable____is_an_error() {
    let refused = ServiceError::new("no");

    assert_eq!(chosen_button(Err(refused.clone())), Err(refused.clone()));
    assert_eq!(chosen_file(Err(refused.clone())), Err(refused));
    assert!(chosen_button(Ok(vec![9])).is_err());
    assert!(chosen_file(Ok(vec![])).is_err());
}
