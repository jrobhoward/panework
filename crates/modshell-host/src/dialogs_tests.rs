#![allow(non_snake_case)]

use modshell_abi::message::ServiceRequest;
use proptest::collection::vec;
use proptest::prelude::{any, proptest};
use rstest::rstest;

use super::*;

fn request(id: u64, method: &str, payload: Vec<u8>) -> Request {
    Request {
        id,
        call: ServiceRequest {
            service: dialogs::SERVICE.to_owned(),
            method: method.to_owned(),
            payload,
        },
    }
}

fn question(buttons: &[&str]) -> Vec<u8> {
    let question = Question {
        title: "a\ntitle".to_owned(),
        text: "two\nlines\u{7}".to_owned(),
        buttons: buttons.iter().map(|&label| label.to_owned()).collect(),
    };
    encode(&question).unwrap()
}

fn save_file(file_name: &str, extensions: &[&str]) -> Vec<u8> {
    let filter = FileFilter {
        name: "Text".to_owned(),
        extensions: extensions.iter().map(|&e| e.to_owned()).collect(),
    };
    let save = SaveFile {
        title: String::new(),
        file_name: file_name.to_owned(),
        filters: vec![filter],
    };
    encode(&save).unwrap()
}

/// With a question of module 0, a file to save of module 1, and another question of module 0.
fn three_dialogs() -> Dialogs {
    let dialogs = Dialogs::default();
    let open = |caller, module, request| dialogs.open(caller, module, &request).unwrap();
    open(0, "a", request(1, "ask", question(&["Yes", "No"])));
    open(
        1,
        "b",
        request(2, "save_file", save_file("n.txt", &["txt"])),
    );
    open(0, "a", request(3, "ask", question(&["OK"])));
    dialogs
}

fn shown(dialogs: &Dialogs) -> Vec<u64> {
    dialogs.shown().iter().map(|dialog| dialog.id).collect()
}

#[test]
fn shown____several_of_one_module____one_after_the_other() {
    let dialogs = three_dialogs();
    assert_eq!(shown(&dialogs), [1, 2]);

    dialogs.answer(1, DialogChoice::Nothing).unwrap();

    assert_eq!(shown(&dialogs), [2, 3]);
}

#[test]
fn open____question____is_cleaned() {
    let dialogs = three_dialogs();

    let shown = dialogs.shown();

    let expected = Dialog {
        id: 1,
        module: "a".to_owned(),
        title: "atitle".to_owned(),
        content: DialogContent::Question {
            text: "two\nlines".to_owned(),
            buttons: vec!["Yes".to_owned(), "No".to_owned()],
        },
    };
    assert_eq!(*shown[0], expected);
}

#[test]
fn module_failed____several_dialogs____all_of_it_vanish() {
    let dialogs = three_dialogs();

    assert!(dialogs.module_failed(0));
    assert!(!dialogs.module_failed(0));

    assert_eq!(shown(&dialogs), [2]);
    assert_eq!(dialogs.answer(1, DialogChoice::Button(0)), None);
}

#[rstest]
#[case::button(1, DialogChoice::Button(1), Ok(&b"\x01\x01"[..]))]
#[case::no_button(1, DialogChoice::Nothing, Ok(&b"\x00"[..]))]
#[case::unknown_button(1, DialogChoice::Button(2), Err("does not fit"))]
#[case::file_for_question(1, DialogChoice::File("/f".into()), Err("does not fit"))]
#[case::file(2, DialogChoice::File("/f".into()), Ok(&b"\x01\x02/f"[..]))]
#[case::no_file(2, DialogChoice::Nothing, Ok(&b"\x00"[..]))]
#[case::button_for_file(2, DialogChoice::Button(0), Err("does not fit"))]
#[case::not_shown(2, DialogChoice::NotShown("no portal".to_owned()), Err("no portal"))]
fn answer____each_choice____fits_the_dialog(
    #[case] id: u64,
    #[case] choice: DialogChoice,
    #[case] expected: Result<&[u8], &str>,
) {
    let dialogs = three_dialogs();

    let answer = dialogs.answer(id, choice.clone()).unwrap();

    assert_eq!(answer.id, id);
    match (answer.result, expected) {
        (AnswerResult::Done(answer), Ok(expected)) => assert_eq!(answer, expected),
        (AnswerResult::Failed(reason), Err(expected)) => {
            assert!(reason.contains(expected), "{reason}");
        }
        (result, expected) => panic!("{result:?} should be {expected:?}"),
    }
    assert_eq!(dialogs.answer(id, choice), None);
}

#[cfg(unix)]
#[test]
fn answer____path_not_unicode____says_so() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let path = OsStr::from_bytes(b"/\xff").into();

    let answer = three_dialogs().answer(2, DialogChoice::File(path)).unwrap();

    let reason = "the path of the file is not Unicode".to_owned();
    assert_eq!(answer.result, AnswerResult::Failed(reason));
}

#[rstest]
#[case::method("other", vec![], "no method shell.dialogs/other")]
#[case::unreadable("ask", vec![0xff], "can't be read")]
#[case::no_buttons("ask", question(&[]), "1 to 5 buttons")]
#[case::many_buttons("ask", question(&["a"; 6]), "1 to 5 buttons")]
#[case::empty_button("ask", question(&["a", "\n"]), "no label")]
#[case::no_extensions("save_file", save_file("", &[]), "needs extensions")]
#[case::many_extensions("save_file", save_file("", &["a"; 21]), "at most 20")]
#[case::pattern("save_file", save_file("", &["t*"]), "needs extensions")]
#[case::dot("save_file", save_file("", &[".txt"]), "needs extensions")]
#[case::empty_extension("save_file", save_file("", &[""]), "needs extensions")]
fn open____not_possible____says_why(
    #[case] method: &str,
    #[case] payload: Vec<u8>,
    #[case] expected: &str,
) {
    let dialogs = Dialogs::default();

    let error = dialogs.open(0, "a", &request(1, method, payload));

    let error = error.unwrap_err();
    assert!(error.contains(expected), "{error}");
    assert_eq!(shown(&dialogs), [0_u64; 0]);
}

#[rstest]
#[case("a note.txt", "a note.txt")]
#[case::other_directory("../../etc/passwd", ".._.._etc_passwd")]
#[case::parent("..", "")]
#[case::windows("C:\\a?.txt. ", "C__a_.txt")]
#[case::line_break("a\nb", "a_b")]
#[case::long(&"é".repeat(200), &"é".repeat(100))]
fn clean_file_name____any_name____stays_in_its_directory(
    #[case] name: &str,
    #[case] expected: &str,
) {
    assert_eq!(clean_file_name(name), expected);
}

#[test]
fn clean_text____very_long____is_cut() {
    let text = clean_text(&"é".repeat(MAX_TEXT + 1));

    assert_eq!(text.chars().count(), MAX_TEXT + 1);
    assert!(text.ends_with('…'));
}

proptest! {
    #[test]
    fn open____arbitrary_bytes____never_panics(
        method in "ask|open_file|save_file",
        payload in vec(any::<u8>(), 0..512),
    ) {
        let dialogs = Dialogs::default();

        let _ = dialogs.open(0, "a", &request(1, &method, payload));

        for dialog in dialogs.shown() {
            assert!(!dialog.title.contains('\n'));
        }
    }

    #[test]
    fn open____arbitrary_texts____are_harmless(name in any::<String>(), extension in any::<String>()) {
        let dialogs = Dialogs::default();

        let _ = dialogs.open(0, "a", &request(1, "save_file", save_file(&name, &[&extension])));

        for dialog in dialogs.shown() {
            let DialogContent::SaveFile { file_name, filters } = &dialog.content else {
                panic!("{dialog:?} should be about saving a file");
            };
            assert!(!file_name.contains(['/', '\\', '\0']) && file_name.len() <= MAX_FILE_NAME);
            assert!(!filters[0].extensions[0].contains(['*', '?', '[', '/']));
        }
    }
}
