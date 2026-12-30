#![allow(non_snake_case)]

use proptest::prelude::{any, proptest};
use rstest::rstest;

use super::*;

#[rstest]
#[case("Mod+S", true, false, "S")]
#[case("Mod+Shift+S", true, true, "S")]
#[case("Mod+1", true, false, "1")]
#[case("F1", false, false, "F1")]
#[case("Shift+F12", false, true, "F12")]
#[case("Mod+Shift+F9", true, true, "F9")]
fn try_from____possible____has_its_parts(
    #[case] text: &str,
    #[case] has_mod: bool,
    #[case] has_shift: bool,
    #[case] key: &str,
) {
    let shortcut = Shortcut::try_from(text.to_owned()).unwrap();

    assert_eq!(shortcut.has_mod(), has_mod);
    assert_eq!(shortcut.has_shift(), has_shift);
    assert_eq!(shortcut.key(), key);
    assert_eq!(shortcut.to_string(), text);
}

#[rstest]
#[case::empty("")]
#[case::letter_alone("S")]
#[case::types_a_letter("Shift+S")]
#[case::other_character_on_each_keyboard("Mod+Shift+1")]
#[case::types_a_character_on_some_keyboards("Mod+Alt+Q")]
#[case::only_one_system("Ctrl+S")]
#[case::other_order("Shift+Mod+S")]
#[case::twice("Mod+Mod+S")]
#[case::lower_case("Mod+s")]
#[case::no_key("Mod+")]
#[case::no_such_key("F13")]
#[case::zero("F0")]
#[case::spaces("Mod + S")]
#[case::not_a_letter("Mod+É")]
fn try_from____not_possible____says_what_is(#[case] text: &str) {
    let error = Shortcut::try_from(text.to_owned()).unwrap_err();

    let message = error.to_string();
    assert!(message.starts_with(&format!("the shortcut {text:?} must be")));
}

proptest! {
    #[test]
    fn try_from____anything____is_refused_or_written_in_the_same_way(
        any_text in any::<String>(),
        close in "(Mod\\+)?(Shift\\+)?(Alt\\+)?(F?[0-9]{1,2}|[A-Za-z])",
    ) {
        for text in [any_text, close] {
            if let Ok(shortcut) = Shortcut::try_from(text.clone()) {
                assert_eq!(shortcut.to_string(), text);
            }
        }
    }
}
