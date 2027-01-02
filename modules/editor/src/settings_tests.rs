#![allow(non_snake_case)]

use super::*;

#[test]
fn checked____values_that_the_page_does_not_allow____are_limited() {
    let settings = |text_size, tab_width| {
        let settings = Settings {
            text_size,
            tab_width,
            ..Settings::default()
        };
        let settings = settings.checked();
        (settings.font().size, settings.indent().width)
    };

    assert_eq!(settings(0, 0), (8.0, 1));
    assert_eq!(settings(20, 2), (20.0, 2));
    assert_eq!(settings(255, 255), (40.0, 16));
}
