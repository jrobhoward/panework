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
    assert_eq!(args.state("id").unwrap(), PathBuf::from("s"));
}

#[rstest]
#[case::no_key(&["--trusted-key"])]
#[case::no_state(&["--state"])]
#[case::no_program(&["--program"])]
#[case::no_renderer(&["--renderer"])]
#[case::unknown_renderer(&["--renderer", "metal"])]
#[case::two_directories(&["a", "b"])]
#[case::unknown_option(&["--trusted-keys", "a.pub"])]
fn parse____wrong_arguments____is_an_error(#[case] args: &[&str]) {
    assert!(parse(args).is_err());
}

#[test]
fn state____not_given____is_a_place_of_the_program() {
    let state = Args::default().state("historian").unwrap();

    assert!(state.is_absolute() && state.ends_with("historian"));
}

#[test]
fn program____given_but_missing____is_an_error() {
    let args = parse(&["--program", "does-not-exist.json"]).unwrap();

    assert!(args.program().is_err());
    // No such file is beside the tests.
    assert_eq!(Args::default().program().unwrap().name, "modshell");
}

#[rstest]
#[case("wgpu", Renderer::Wgpu)]
#[case("opengl", Renderer::Glow)]
fn parse____renderer____is_returned(#[case] name: &str, #[case] expected: Renderer) {
    let args = parse(&["--renderer", name]).unwrap();

    assert_eq!(args.renderer, Some(expected));
}

#[test]
fn wgpu_options____windows____are_for_direct3d_unless_chosen() {
    let backends = |chosen| match wgpu_options(chosen).wgpu_setup {
        WgpuSetup::CreateNew(setup) => setup.instance_descriptor.backends,
        WgpuSetup::Existing(_) => panic!("there is no setup yet"),
    };

    assert_eq!(backends(None) == Backends::DX12, cfg!(windows));
    // What `WgpuConfiguration` read from the environment stays.
    let unchanged = match WgpuConfiguration::default().wgpu_setup {
        WgpuSetup::CreateNew(setup) => setup.instance_descriptor.backends,
        WgpuSetup::Existing(_) => panic!("there is no setup yet"),
    };
    assert_eq!(backends(Some(Backends::VULKAN)), unchanged);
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
