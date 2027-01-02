#![allow(non_snake_case)]

use rstest::rstest;

use super::*;
use crate::text::Indent;

/// What the object at `|` contains. Whole lines end with a line end.
fn object(marked: &str, kind: Kind, is_around: bool) -> Option<String> {
    let (before, after) = marked.split_once('|').unwrap();
    let indent = Indent {
        width: 4,
        with_tabs: false,
    };
    let text = Text::new(&format!("{before}{after}"), indent);
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    let from = Pos::new(before.matches('\n').count(), before.len() - start);
    let span = Object { kind, is_around }.span(&text, from)?;
    Some(span.content(&text).text)
}

#[rstest]
#[case("one t|wo three", false, "two", "two ")]
#[case("one |two", false, "two", " two")]
#[case("  |one", false, "one", "one")]
#[case("one| two", false, " ", " two")]
#[case("f(a|.b) c", false, ".", ".")]
#[case("f(a|.b) c", true, "f(a.b)", "f(a.b) ")]
#[case("|", false, "", "")]
fn word____each_place____has_its_spaces_only_around_it(
    #[case] text: &str,
    #[case] is_big: bool,
    #[case] inner: &str,
    #[case] around: &str,
) {
    let kind = Kind::Word { is_big };

    assert_eq!(object(text, kind, false).unwrap(), inner);
    assert_eq!(object(text, kind, true).unwrap(), around);
}

#[rstest]
#[case(r#"f("a|b", "c")"#, Some("ab"))]
#[case(r#"f(|"ab", "c")"#, Some("ab"))]
#[case(r#"|f("ab", "c")"#, Some("ab"))]
#[case(r#"f("ab"|, "c")"#, Some("c"))]
#[case(r#""a\"|b""#, Some(r#"a\"b"#))]
#[case(r#""a" |b"#, None)]
#[case("|", None)]
fn quotes____each_place____finds_the_pair(#[case] text: &str, #[case] expected: Option<&str>) {
    assert_eq!(object(text, Kind::Quotes('"'), false).as_deref(), expected);
}

#[test]
fn quotes____around____takes_the_spaces_after_them() {
    let object = |text| object(text, Kind::Quotes('"'), true).unwrap();

    assert_eq!(object(r#"a "|b" c"#), r#""b" "#);
    assert_eq!(object(r#"a "|b""#), r#" "b""#);
}

#[rstest]
#[case("f(a, g(|b), c)", Some("b"), Some("(b)"))]
#[case("f(a|, g(b), c)", Some("a, g(b), c"), Some("(a, g(b), c)"))]
#[case("f|(a)", Some("a"), Some("(a)"))]
#[case("f(a|)", Some("a"), Some("(a)"))]
#[case("f(\n  |a,\n  b\n)", Some("  a,\n  b\n"), Some("(\n  a,\n  b\n)"))]
#[case("f(|\n)", Some(""), Some("(\n)"))]
#[case("f(a|,\n b)", Some("a,\n b"), Some("(a,\n b)"))]
#[case("|a (b)", None, None)]
#[case("(|a", None, None)]
fn brackets____each_place____finds_the_pair(
    #[case] text: &str,
    #[case] inner: Option<&str>,
    #[case] around: Option<&str>,
) {
    let kind = Kind::Brackets('(', ')');

    assert_eq!(object(text, kind, false).as_deref(), inner);
    assert_eq!(object(text, kind, true).as_deref(), around);
}

#[rstest]
#[case("a\n|b\n\n\nc\n", "a\nb\n", "a\nb\n\n\n")]
#[case("a\n\n|b\nc\n", "b\nc\n", "\nb\nc\n")]
#[case("a\n|\nb", "\n", "\nb\n")]
fn paragraph____each_place____consists_of_lines(
    #[case] text: &str,
    #[case] inner: &str,
    #[case] around: &str,
) {
    assert_eq!(object(text, Kind::Paragraph, false).unwrap(), inner);
    assert_eq!(object(text, Kind::Paragraph, true).unwrap(), around);
}
