#![allow(non_snake_case)]

use super::*;

#[test]
fn pixels____any_size____is_between_one_and_the_limit() {
    assert_eq!(pixels(10.4, 100), 10);
    assert_eq!(pixels(1000.0, 100), 100);
    for side in [0.0, -5.0, f32::NAN] {
        assert_eq!(pixels(side, 100), 1);
    }
    assert_eq!(pixels(f32::INFINITY, 0), 1);
}

#[cfg(target_os = "linux")]
#[path = "canvas_vulkan_tests.rs"]
mod vulkan;

#[cfg(windows)]
#[path = "canvas_dx12_tests.rs"]
mod dx12;
