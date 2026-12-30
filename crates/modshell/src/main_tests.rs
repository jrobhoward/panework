#![allow(non_snake_case)]

use rstest::rstest;
use tempfile::TempDir;

use super::*;

fn parse(args: &[&str]) -> Result<Args> {
    Args::parse(args.iter().map(OsString::from))
}

#[test]
fn parse____key_and_directory____returns_both() {
    let args = parse(&["--trusted-key", "a.pub", "--state", "s", "dir"]).unwrap();

    assert_eq!(args.trusted_key, Some("a.pub".into()));
    assert_eq!(args.modules, Some("dir".into()));
    assert_eq!(args.state().unwrap(), PathBuf::from("s"));
}

#[rstest]
#[case::no_key(&["--trusted-key"])]
#[case::no_state(&["--state"])]
#[case::no_renderer(&["--renderer"])]
#[case::unknown_renderer(&["--renderer", "metal"])]
#[case::two_directories(&["a", "b"])]
#[case::unknown_option(&["--trusted-keys", "a.pub"])]
fn parse____wrong_arguments____is_an_error(#[case] args: &[&str]) {
    assert!(parse(args).is_err());
}

#[rstest]
#[case("wgpu", Renderer::Wgpu)]
#[case("opengl", Renderer::Glow)]
fn parse____renderer____is_returned(#[case] name: &str, #[case] expected: Renderer) {
    let args = parse(&["--renderer", name]).unwrap();

    assert_eq!(args.renderer, Some(expected));
}

#[test]
fn trust____unusable_key_file____is_an_error() {
    let dir = TempDir::new().unwrap();
    let empty = dir.path().join("empty.pub");
    fs::write(&empty, "untrusted comment: nothing\n").unwrap();

    for path in [empty, dir.path().join("missing.pub")] {
        let args = Args {
            trusted_key: Some(path),
            ..Args::default()
        };

        assert!(args.trust().is_err());
    }
}

#[test]
fn trust____no_key____trusts_anyone() {
    assert_eq!(Args::default().trust().unwrap(), Trust::Anyone);
}
