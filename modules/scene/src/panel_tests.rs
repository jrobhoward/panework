//! The panel without a GPU. `crates/modshell-host/tests/canvas_tests.rs` has a test that draws the cubes.
#![allow(non_snake_case)]

use modshell_sdk::testing::Harness;

use super::*;

#[test]
fn panel____no_gpu____says_so_and_goes_on() {
    let mut test = Harness::<Scene>::new(include_str!("../module.json"));

    test.command("scene.show");
    let mut panel = test.panel("scene.main");
    let reason = "The cubes can't be drawn: not available on this system or renderer.";
    assert!(panel.shows(reason), "{}", panel.text());
    assert_eq!(panel.widget("Turn").on, Some(false));
    panel.click("Turn");

    assert_eq!(panel.widget("Turn").on, Some(true));
    assert!(panel.shows(reason));
}
