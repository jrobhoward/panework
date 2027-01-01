#![allow(non_snake_case)]

use super::*;
use crate::egui::{Pos2, pos2};

fn drag(dropped: Option<Vec<SelectionItem>>) -> Drag {
    Drag {
        pos: [5.0, 5.0],
        kinds: vec!["a".into(), "b".into()],
        dropped,
    }
}

/// What `zone` returns, and whether it accepted.
fn ask(to: Pos2, kinds: &[&str]) -> (DropZone, bool) {
    let mut accepted = false;
    let found = zone(Rect::from_min_max(Pos2::ZERO, to), kinds, || {
        accepted = true
    });
    (found, accepted)
}

#[test]
fn zone____drag_over_it____accepts_only_its_kinds_and_place() {
    let inside = pos2(10.0, 10.0);
    assert_eq!(ask(inside, &["b"]), (DropZone::Empty, false));
    set(Some(drag(None)));

    assert_eq!(ask(inside, &["c"]), (DropZone::Empty, false));
    assert_eq!(ask(pos2(4.0, 4.0), &["b"]), (DropZone::Empty, false));
    assert_eq!(ask(inside, &["c", "b"]), (DropZone::Hovered, true));
    assert_eq!(ask(inside, &["b"]), (DropZone::Hovered, true));
    set(None);

    assert_eq!(ask(inside, &["b"]), (DropZone::Empty, false));
}

#[test]
fn zone____dropped____returns_the_items_once() {
    let items = vec![SelectionItem {
        kind: "b".into(),
        data: vec![1],
    }];
    set(Some(drag(Some(items.clone()))));

    assert_eq!(ask(pos2(4.0, 4.0), &["b"]), (DropZone::Empty, false));
    assert_eq!(
        ask(pos2(9.0, 9.0), &["b"]),
        (DropZone::Dropped(items), true)
    );
    assert_eq!(ask(pos2(9.0, 9.0), &["b"]), (DropZone::Empty, false));
}
