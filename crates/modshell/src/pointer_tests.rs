#![allow(non_snake_case)]

use egui::{Rect, pos2};

use super::*;

#[test]
fn in_window____zoomed_or_not____is_measured_from_the_window() {
    // On a screen to the left of the main one.
    let window = Rect::from_min_max(pos2(-500.0, 100.0), pos2(-100.0, 400.0));

    let place = in_window(pos2(-490.0, 120.0), 1.0, window);
    let zoomed = in_window(pos2(-980.0, 240.0), 2.0, window);

    assert_eq!(place, Some(pos2(10.0, 20.0)));
    assert_eq!(zoomed, Some(pos2(10.0, 20.0)));
}

#[test]
fn in_window____elsewhere____is_none() {
    let window = Rect::from_min_max(pos2(10.0, 10.0), pos2(20.0, 20.0));

    assert_eq!(in_window(pos2(5.0, 15.0), 1.0, window), None);
}
