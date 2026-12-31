#![allow(non_snake_case)]

use modshell_abi::encode;
use modshell_abi::message::SelectionItem;
use proptest::collection::vec;
use proptest::prelude::{any, proptest};

use super::*;

fn selection(kinds: &[&str]) -> Vec<u8> {
    let items = kinds.iter().map(|kind| SelectionItem {
        kind: (*kind).to_owned(),
        data: Vec::new(),
    });
    let items = items.collect();
    encode(&Selection { items }).unwrap()
}

#[test]
fn set____same_or_nothing_from_another____changes_nothing() {
    let selected = Selected::default();

    assert_eq!(selected.set(0, &selection(&["a"])), Ok(true));
    assert!(selected.take_changed());

    assert_eq!(selected.set(0, &selection(&["a"])), Ok(false));
    assert_eq!(selected.set(1, &selection(&[])), Ok(false));
    assert!(!selected.has_changed() && selected.has("a"));
    // Another module that selects the same is the one that it comes from now.
    assert_eq!(selected.set(1, &selection(&["a"])), Ok(true));
    assert_eq!(selected.get().1, Some(1));
}

#[test]
fn module_failed____own_or_other____clears_only_its_own() {
    let selected = Selected::default();
    selected.set(0, &selection(&["a"])).unwrap();
    selected.take_changed();

    selected.module_failed(1);
    assert!(!selected.is_empty() && !selected.has_changed());

    selected.module_failed(0);
    assert!(selected.is_empty() && selected.has_changed());
}

#[test]
fn set____too_large____is_refused() {
    let items = vec![SelectionItem {
        kind: "a".to_owned(),
        data: vec![0; MAX_SIZE],
    }];
    let selection = encode(&Selection { items }).unwrap();

    let refused = Selected::default().set(0, &selection);

    assert!(refused.unwrap_err().contains("too large"));
}

proptest! {
    #[test]
    fn set____anything____never_panics(bytes in vec(any::<u8>(), 0..200)) {
        let _ = Selected::default().set(0, &bytes);
        let _ = read_drag(&bytes);
    }
}
