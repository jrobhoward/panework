#![allow(non_snake_case)]

use pw_abi::message::ServiceRequest;
use pw_abi::status;

use super::*;
use crate::Answer;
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

    assert_eq!(id, RequestId::new(7));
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

/// What the shell sends. See `Dialogs` in `pw-rules`.
#[test]
fn answers____as_the_shell_sends_them____can_be_read() {
    let mut code = status::OK;
    let host = host(&mut code);
    let button = host.ask("a", "b", &["Yes", "No"]).unwrap();
    let file = host.open_file("a", &[]).unwrap();
    let sent = |result| Answer::new(7, Ok(result));

    let second = sent(encode(&Some(1_u32)).unwrap());
    assert_eq!(second.to(button), Some(Ok(Some(1))));
    let nothing = sent(encode(&None::<u32>).unwrap());
    assert_eq!(nothing.to(button), Some(Ok(None)));
    let path = sent(encode(&Some("/a/é.txt".to_owned())).unwrap());
    assert_eq!(path.to(file), Some(Ok(Some("/a/é.txt".into()))));
    let nothing = sent(encode(&None::<String>).unwrap());
    assert_eq!(nothing.to(file), Some(Ok(None)));
    assert!(sent(vec![9]).to(button).unwrap().is_err());
    assert!(sent(Vec::new()).to(file).unwrap().is_err());
}
