#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

#[rstest]
#[case("file:///home/a/b.txt", Some("/home/a/b.txt"))]
#[case::escaped("file:///a%20b/%C3%A9%23.txt", Some("/a b/é#.txt"))]
#[case::other_computer("file://server/a.txt", None)]
#[case::not_a_file("https://example.com/a.txt", None)]
#[case::no_uri("/a.txt", None)]
fn to_path____any_answer____is_a_local_file(#[case] uri: &str, #[case] expected: Option<&str>) {
    assert_eq!(to_path(uri), expected.map(PathBuf::from));
}

#[rstest]
#[case("txt", &["*.TXT", "*.txt"])]
#[case::mixed("Rmd", &["*.RMD", "*.Rmd", "*.rmd"])]
#[case::digits("7", &["*.7"])]
fn patterns____any_extension____cover_both_cases(
    #[case] extension: &str,
    #[case] expected: &[&str],
) {
    assert_eq!(patterns(extension), expected);
}
