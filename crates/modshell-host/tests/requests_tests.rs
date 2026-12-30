//! Requests that are answered later. The modules are two instances of `crashy`, whose answer to the last call
//! is its saved state. None of their panels is shown.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use egui::Context;
use modshell_host::{Catalogue, StateDir, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir};
use rstest::rstest;
use tempfile::TempDir;

const CALLER: &str = r#"{ "manifest_version": 1, "id": "caller", "version": "1.0.0", "abi": 1,
    "requires": [{ "service": "peer.relay", "version": "^1" }],
    "contributes": { "commands": [
        { "id": "caller.request-later", "title": "L" },
        { "id": "caller.request-never", "title": "N" },
        { "id": "caller.request-forget", "title": "F" },
        { "id": "caller.request-refuse", "title": "R" },
        { "id": "caller.request-panic", "title": "P" },
        { "id": "caller.panic", "title": "X" }
    ] } }"#;
const PEER: &str = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 1,
    "provides": [{ "service": "peer.relay", "version": "1.0.0" }],
    "contributes": { "commands": [{ "id": "peer.panic", "title": "P" }] } }"#;

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    fn new() -> Self {
        Self::with(CALLER, &ModuleLibrary::build("crashy"))
    }

    /// `peer` is the library of the module that answers.
    fn with(caller: &str, peer: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new()
            .with_module_as("caller", "crashy", caller)
            .with_bundle("peer", PEER, peer.path());
        let state = TempDir::new().unwrap();
        let ctx = Context::default();
        let dir = Some(StateDir::new(state.path()));
        Self {
            catalogue: Catalogue::scan(&ctx, modules.path(), Trust::Anyone, dir),
            ctx,
            state,
            _modules: modules,
        }
    }

    /// Runs a command of the caller, and then does what follows a frame.
    fn run(&self, command: &str) {
        let command = format!("caller.{command}");
        self.catalogue.run_command(&command).unwrap();
        self.catalogue.deliver_changes();
    }

    /// The last answer that the caller got.
    fn answer(&self) -> String {
        self.catalogue.save();
        fs::read_to_string(self.state.path().join("module-caller.state")).unwrap()
    }

    fn problems(&self) -> Vec<String> {
        let problems = self.catalogue.problems();
        problems.iter().map(|p| p.source.clone()).collect()
    }
}

#[rstest]
#[case::egui_038(ModuleLibrary::build("crashy"))]
#[case::egui_035(ModuleLibrary::build_crashy_on_egui_035())]
fn request____answered_by_a_thread____arrives_without_a_panel(#[case] peer: ModuleLibrary) {
    let fixture = Fixture::with(CALLER, &peer);

    fixture
        .catalogue
        .run_command("caller.request-later")
        .unwrap();
    assert!(!fixture.catalogue.is_loaded("peer"));
    fixture.catalogue.deliver_changes();
    assert!(fixture.catalogue.is_loaded("peer"));
    assert_eq!(fixture.answer(), "requested");

    // Frames of the shell go on meanwhile. The thread asks for one when it is done.
    let start = Instant::now();
    while fixture.answer() == "requested" {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(5));
        fixture.catalogue.deliver_changes();
    }
    assert_eq!(fixture.answer(), "done: a request");
    assert!(fixture.ctx.has_requested_repaint());
}

#[rstest]
#[case::refused("request-refuse", "no answer: refused on purpose")]
#[case::dropped("request-forget", "no answer: the service gave no answer")]
fn request____answered_at_once____takes_one_frame(#[case] command: &str, #[case] answer: &str) {
    let fixture = Fixture::new();

    fixture.run(command);

    assert_eq!(fixture.answer(), answer);
    assert_eq!(fixture.problems(), Vec::<String>::new());
}

#[test]
fn request____provider_panics____caller_hears_why() {
    let fixture = Fixture::new();

    fixture.run("request-panic");
    let first = fixture.answer();
    fixture.run("request-later");

    assert_eq!(first, "no answer: the module peer has failed");
    assert_eq!(fixture.answer(), first);
    assert_eq!(fixture.problems(), ["peer"]);
}

#[test]
fn request____provider_fails_later____caller_hears_why() {
    let fixture = Fixture::new();
    fixture.run("request-never");
    assert_eq!(fixture.answer(), "requested");

    fixture.catalogue.run_command("peer.panic").unwrap_err();
    fixture.catalogue.deliver_changes();

    let answer = fixture.answer();
    assert_eq!(answer, "no answer: the module peer has failed");
}

#[test]
fn request____caller_fails____answer_is_dropped() {
    let fixture = Fixture::new();
    fixture.run("request-later");

    fixture.catalogue.run_command("caller.panic").unwrap_err();
    for _ in 0..30 {
        fixture.catalogue.deliver_changes();
        thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(fixture.problems(), ["caller"]);
    assert!(fixture.catalogue.is_loaded("peer"));
}

#[test]
fn request____service_not_required____is_not_found() {
    let caller = CALLER.replace(
        r#""requires": [{ "service": "peer.relay", "version": "^1" }],"#,
        "",
    );
    let fixture = Fixture::with(&caller, &ModuleLibrary::build("crashy"));

    fixture.run("request-later");

    assert_eq!(fixture.answer(), "not found");
    assert!(!fixture.catalogue.is_loaded("peer"));
}
