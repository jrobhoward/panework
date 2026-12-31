#![allow(non_snake_case)]

use super::*;

#[test]
fn checked____sizes_that_nobody_can_read____are_limited() {
    let size = |text_size| Settings { text_size }.checked().font().size;

    assert_eq!(size(0), 8.0);
    assert_eq!(size(20), 20.0);
    assert_eq!(size(255), 40.0);
}
