#![allow(non_snake_case)]

use egui::RawInput;
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// What egui uses after a frame with these options.
fn applied(json: &str) -> Appearance {
    let ctx = Context::default();
    Appearance::decode(json.as_bytes()).unwrap().apply(&ctx);
    let output = ctx.run_ui(RawInput::default(), |_| {});
    output.drop_without_applying_deltas();
    Appearance::of(&ctx)
}

#[rstest]
#[case::system("system", 100)]
#[case::light("light", 120)]
#[case::dark("dark", 70)]
fn decode____saved____is_what_egui_uses(#[case] theme: &str, #[case] size: u16) {
    let json = format!(r#"{{ "version": 1, "theme": "{theme}", "size": {size} }}"#);

    let appearance = applied(&json);

    assert_eq!(Appearance::decode(json.as_bytes()), Ok(appearance));
    assert_eq!(appearance.size, size);
    let encoded = appearance.encode().unwrap();
    assert_eq!(Appearance::decode(&encoded), Ok(appearance));
}

#[rstest]
#[case::too_small(0, 20)]
#[case::too_large(65_535, 500)]
fn apply____size_that_nobody_can_use____is_limited(#[case] size: u16, #[case] expected: u16) {
    let json = format!(r#"{{ "version": 1, "theme": "dark", "size": {size} }}"#);

    assert_eq!(applied(&json).size, expected);
}

#[rstest]
#[case::later_version(r#"{ "version": 2, "theme": "dark", "size": 100 }"#)]
#[case::unknown_theme(r#"{ "version": 1, "theme": "pink", "size": 100 }"#)]
#[case::size_of_another_type(r#"{ "version": 1, "theme": "dark", "size": 1.5 }"#)]
fn decode____not_usable____is_an_error(#[case] json: &str) {
    assert!(Appearance::decode(json.as_bytes()).is_err());
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____does_not_panic(bytes: Vec<u8>) {
        let _ = Appearance::decode(&bytes);
    }
}
