#![allow(non_snake_case)]

use std::collections::BTreeMap;
use std::fmt::Debug;

use proptest::prelude::*;
use rstest::rstest;
use serde::Deserialize;

use super::*;

/// The first is not above the second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Range(u32, u32);

impl Message for Range {
    fn check(&self) -> Result<(), MessageError> {
        if self.0 <= self.1 {
            Ok(())
        } else {
            Err(MessageError::Invalid("the range is reversed"))
        }
    }
}

#[test]
fn encode____message____has_pinned_bytes() {
    assert_eq!(Range(1, 300).encode(), Ok(vec![1, 0xac, 2]));
}

#[test]
fn decode____more_bytes_than_needed____is_refused() {
    assert_eq!(Range::decode(&[1, 2]), Ok(Range(1, 2)));
    assert_eq!(Range::decode(&[1, 2, 0]), Err(MessageError::Unreadable));
    assert_eq!(Range::decode(&[1]), Err(MessageError::Unreadable));
}

#[test]
fn decode____broken_promise____says_which() {
    let decoded = Range::decode(&[2, 1]);

    assert_eq!(decoded, Err(MessageError::Invalid("the range is reversed")));
}

/// Modules are built at different times, so these bytes may never change.
#[rstest]
#[case::nothing((), &[])]
#[case::text("é".to_owned(), &[0xc3, 0xa9])]
#[case::number(300_u64, &[0xac, 2])]
#[case::index(Some(1_usize), &[1, 1])]
#[case::no_text(None::<String>, &[0])]
#[case::text_inside(Some("a".to_owned()), &[1, 1, b'a'])]
#[case::path(PathBuf::from("/a"), &[2, b'/', b'a'])]
#[case::list(vec![true, false], &[2, 1, 0])]
fn encode____type_of_the_library____has_pinned_bytes<T: Message + Debug + PartialEq>(
    #[case] message: T,
    #[case] expected: &[u8],
) {
    let bytes = message.encode().unwrap();

    assert_eq!(bytes, expected);
    assert_eq!(T::decode(&bytes), Ok(message));
}

#[test]
fn decode____text____has_to_be_utf_8() {
    assert_eq!(String::decode(&[0xff]), Err(MessageError::Unreadable));
}

/// A service that has nothing to say can send anything, such as `null`.
#[test]
fn decode____nothing____ignores_what_is_there() {
    assert_eq!(<() as Message>::decode(b"null"), Ok(()));
}

#[test]
fn decode____list_or_option____checks_what_is_inside() {
    let reversed = Err(MessageError::Invalid("the range is reversed"));

    assert_eq!(Vec::<Range>::decode(&[2, 1, 2, 2, 1]), reversed);
    assert_eq!(
        Option::<Range>::decode(&[1, 2, 1]),
        Err(MessageError::Invalid("the range is reversed"))
    );
}

#[test]
fn encode____type_that_the_format_does_not_know____is_an_error() {
    #[derive(Serialize, Deserialize)]
    struct Flat {
        #[serde(flatten)]
        rest: BTreeMap<String, u8>,
    }
    impl Message for Flat {}

    let flat = Flat {
        rest: BTreeMap::from([("a".to_owned(), 1)]),
    };

    assert_eq!(flat.encode(), Err(MessageError::Unwritable));
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____is_refused_or_keeps_the_promise(bytes: Vec<u8>) {
        if let Ok(Range(from, to)) = Range::decode(&bytes) {
            prop_assert!(from <= to);
        }
    }

    #[test]
    fn decode____what_encode_returned____is_the_same(from in 0..1000_u32, length: u16) {
        let range = Range(from, from + u32::from(length));

        prop_assert_eq!(Range::decode(&range.encode().unwrap()), Ok(range));
    }
}
