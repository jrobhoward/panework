#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

#[rstest]
#[case("https://example.com", true)]
#[case("HTTP://example.com", true)]
#[case("mailto:a@example.com", true)]
#[case("file:///etc/passwd", false)]
#[case("/usr/bin/true", false)]
#[case("", false)]
fn is_web_address____each_scheme____allows_only_the_web(#[case] url: &str, #[case] allowed: bool) {
    assert_eq!(is_web_address(url), allowed);
}

#[test]
fn last_of_each____many_outputs____opens_only_one_page() {
    let url = |name: &str| UiOutput::OpenUrl(name.to_owned());
    let text = |text: &str| UiOutput::CopyText(text.to_owned());

    let outputs = Outputs::last_of_each(vec![url("a"), text("b"), url("c"), text("d")]);

    let expected = Outputs {
        text: Some("d".to_owned()),
        url: Some("c".to_owned()),
    };
    assert_eq!(outputs, expected);
}
