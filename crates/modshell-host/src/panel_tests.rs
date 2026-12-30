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
