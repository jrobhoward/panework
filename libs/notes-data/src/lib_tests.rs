#![allow(non_snake_case)]

use proptest::prelude::*;

use super::*;

/// Modules are built at different times, so what is here may only change with the version of the service.
#[test]
fn messages____encoded____have_pinned_bytes() {
    let list = NoteList {
        notes: vec![Note {
            id: 7,
            title: "A".to_owned(),
            text: "A\nb".to_owned(),
        }],
    };

    let json = br#"[{"id":7,"title":"A","text":"A\nb"}]"#;
    assert_eq!(list.encode().unwrap(), json);
    assert_eq!(NoteList::decode(json), Ok(list));
    assert_eq!(NoteId(7).encode().unwrap(), b"7");
    assert_eq!(NoteId::decode(b"7"), Ok(NoteId(7)));
    assert_eq!(Done.encode().unwrap(), b"null");
    assert_eq!(Done::decode(b"null"), Ok(Done));
}

#[test]
fn decode____note_with_more_fields____is_read() {
    let json = br#"[{ "id": 1, "title": "", "text": "", "color": "red" }]"#;

    assert_eq!(NoteList::decode(json).unwrap().notes.len(), 1);
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____does_not_panic(bytes: Vec<u8>) {
        let _ = NoteList::decode(&bytes);
        let _ = NoteId::decode(&bytes);
        let _ = Done::decode(&bytes);
    }
}
