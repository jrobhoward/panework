#![allow(non_snake_case)]

use proptest::prelude::*;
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
    assert_eq!(Range(1, 300).encode(), [1, 0xac, 2]);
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

        prop_assert_eq!(Range::decode(&range.encode()), Ok(range));
    }
}
