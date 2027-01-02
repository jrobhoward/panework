#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

#[rstest]
#[case("w", Some(LineCommand::Save))]
#[case(" wq ", Some(LineCommand::SaveAndClose))]
#[case("q!", Some(LineCommand::Discard))]
#[case("12", Some(LineCommand::GoTo(12)))]
#[case("$", Some(LineCommand::LastLine))]
#[case("w other.txt", None)]
#[case("s/a/b/", None)]
#[case("99999999999999999999999", None)]
#[case("-1", None)]
#[case("", None)]
fn parse____each_line____is_a_command_or_not(
    #[case] line: &str,
    #[case] expected: Option<LineCommand>,
) {
    assert_eq!(parse(line), expected);
}
