#![allow(non_snake_case)]

use super::*;

fn start(label: &str) -> DragStart {
    let item = |kind: &str| SelectionItem {
        kind: kind.to_owned(),
        data: vec![1],
    };
    DragStart {
        label: label.to_owned(),
        items: vec![item("b"), item("a"), item("b")],
    }
}

#[test]
fn start____module_draws_no_panel____is_refused() {
    let drags = Drags::default();

    assert_eq!(drags.start(0, start("")), status::NOT_FOUND);
    // Another one draws, and called this one.
    drags.set_drawing(Some((1, "p")));
    assert_eq!(drags.start(0, start("")), status::NOT_FOUND);
    assert_eq!(drags.accept(0), status::NOT_FOUND);
    assert!(!drags.accepts());

    assert!(drags.at("p", Some([0.0, 0.0])).is_none());
}

#[test]
fn start____twice____keeps_the_first() {
    let drags = Drags::default();
    drags.set_drawing(Some((0, "p")));

    assert_eq!(drags.start(0, start("")), status::OK);
    assert_eq!(drags.start(0, start("")), status::BUSY);
}

#[test]
fn at____over_a_panel____has_kinds_but_no_items() {
    let drags = Drags::default();
    drags.set_drawing(Some((0, "p")));
    drags.start(0, start(""));

    let drag = drags.at("q", Some([1.0, 2.0])).unwrap();

    assert_eq!(drag.kinds, ["a", "b"]);
    assert_eq!(drag.dropped, None);
    assert_eq!(drags.at("r", None), None);
}

#[test]
fn shorten____long_or_with_line_breaks____fits_on_one_line() {
    assert_eq!(shorten("a\nb\u{7}"), "ab");
    assert_eq!(shorten(&"é".repeat(61)), format!("{}…", "é".repeat(60)));
    assert_eq!(shorten(&"é".repeat(60)), "é".repeat(60));
}
