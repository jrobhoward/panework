//! Modules that call each other, and what they save. The modules are two instances of `crashy`, whose
//! answer to the last call is its saved state.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "helper functions of tests are not covered by clippy.toml"
)]

use std::fs;

use egui::Context;
use modshell_host::{Catalogue, HostError, StateDir, Trust};
use modshell_testing::ModulesDir;
use tempfile::TempDir;

const CALLER: &str = r#"{ "manifest_version": 1, "id": "caller", "version": "1.0.0", "abi": 1,
    "requires": [{ "service": "peer.relay", "version": "^1" }],
    "contributes": {
        "commands": [
            { "id": "caller.cycle", "title": "C", "panel": "caller.main" },
            { "id": "caller.peer-refuse", "title": "R" },
            { "id": "caller.peer-panic", "title": "P" },
            { "id": "caller.panic", "title": "X" }
        ],
        "panels": [{ "id": "caller.main", "title": "Caller" }]
    } }"#;
const PEER: &str = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 1,
    "provides": [{ "service": "peer.relay", "version": "1.0.0" }],
    "contributes": { "panels": [{ "id": "peer.main", "title": "Peer" }] } }"#;

struct Fixture {
    catalogue: Catalogue,
    modules: ModulesDir,
    state: TempDir,
}

impl Fixture {
    fn new(caller: &str) -> Self {
        let modules = ModulesDir::new()
            .with_module_as("caller", "crashy", caller)
            .with_module_as("peer", "crashy", PEER);
        let state = TempDir::new().unwrap();
        Self {
            catalogue: scan(&modules, &state),
            modules,
            state,
        }
    }

    /// What the caller was answered.
    fn answer(&self) -> String {
        self.catalogue.save();
        self.saved("caller").unwrap()
    }

    fn saved(&self, module: &str) -> Option<String> {
        let file = format!("module-{module}.state");
        fs::read_to_string(self.state.path().join(file)).ok()
    }

    /// Starts again with the same modules and state.
    fn restart(&mut self) {
        self.catalogue = scan(&self.modules, &self.state);
    }

    fn problems(&self) -> Vec<String> {
        let problems = self.catalogue.problems();
        problems.iter().map(ToString::to_string).collect()
    }
}

fn scan(modules: &ModulesDir, state: &TempDir) -> Catalogue {
    let state = StateDir::new(state.path());
    Catalogue::scan(
        &Context::default(),
        modules.path(),
        Trust::Anyone,
        Some(state),
    )
}

#[test]
fn call_service____provider_calls_back____is_busy() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.answer(), "the command was: busy");
    assert_eq!(fixture.problems(), Vec::<String>::new());
    // Both still work.
    fixture.catalogue.run_command("caller.cycle").unwrap();
}

#[test]
fn call_service____provider_not_loaded____is_loaded() {
    let fixture = Fixture::new(CALLER);
    fixture.catalogue.create_panel("caller.main").unwrap();
    assert!(!fixture.catalogue.is_loaded("peer"));

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert!(fixture.catalogue.is_loaded("peer"));
}

#[test]
fn call_service____refused____provider_goes_on() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.peer-refuse").unwrap();

    assert_eq!(fixture.answer(), "the other module failed");
    assert_eq!(fixture.problems(), Vec::<String>::new());
    fixture.catalogue.run_command("caller.cycle").unwrap();
    assert_eq!(fixture.answer(), "the command was: busy");
}

#[test]
fn call_service____provider_panics____caller_goes_on() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.peer-panic").unwrap();
    assert_eq!(fixture.answer(), "the other module failed");
    // From now on, the provider refuses everything.
    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.answer(), "the other module failed");
    let problems = fixture.problems();
    assert!(problems[0].starts_with("peer: "), "{problems:?}");
}

#[test]
fn call_service____not_required_in_manifest____is_not_found() {
    let requires = r#""requires": [{ "service": "peer.relay", "version": "^1" }],"#;
    let fixture = Fixture::new(&CALLER.replace(requires, ""));

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.answer(), "not found");
    assert!(!fixture.catalogue.is_loaded("peer"));
}

#[test]
fn run_command____panics____is_a_problem_and_others_go_on() {
    let fixture = Fixture::new(CALLER);

    let error = fixture.catalogue.run_command("caller.panic").unwrap_err();

    assert!(matches!(error, HostError::Call { .. }));
    assert_eq!(fixture.problems().len(), 1);
    fixture.catalogue.create_panel("peer.main").unwrap();
}

#[test]
fn take_panels_to_show____command_with_panel____is_returned_once() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.catalogue.take_panels_to_show(), ["caller.main"]);
    assert!(fixture.catalogue.take_panels_to_show().is_empty());
}

#[test]
fn save____restarted____module_has_its_state_back() {
    let mut fixture = Fixture::new(CALLER);
    fixture.catalogue.run_command("caller.cycle").unwrap();
    let before = fixture.answer();
    fixture.restart();

    // Loads the module, which then saves what it was given.
    fixture.catalogue.create_panel("caller.main").unwrap();
    fs::remove_file(fixture.state.path().join("module-caller.state")).unwrap();

    assert_eq!(fixture.answer(), before);
}

#[test]
fn save____module_failed____keeps_the_older_state() {
    let fixture = Fixture::new(CALLER);
    fixture.catalogue.run_command("caller.cycle").unwrap();
    let before = fixture.answer();

    fixture.catalogue.run_command("caller.panic").unwrap_err();
    fixture.catalogue.save();

    assert_eq!(fixture.saved("caller"), Some(before));
}

#[test]
fn restore____state_is_refused____is_kept_under_another_name() {
    let fixture = Fixture::new(CALLER);
    let dir = fixture.state.path();
    fs::write(dir.join("module-caller.state"), "bad").unwrap();

    fixture.catalogue.run_command("caller.cycle").unwrap();
    let answer = fixture.answer();

    let kept = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let kept = kept.filter(|path| fs::read(path).is_ok_and(|contents| contents == b"bad"));
    assert_eq!(kept.count(), 1);
    assert_eq!(answer, "the command was: busy");
    let problems = fixture.problems();
    assert!(
        problems[0].contains("saved state can't be used"),
        "{problems:?}"
    );
}
