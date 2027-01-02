//! Standard commands such as Undo, which panels offer and the shell passes on. The module is `crashy`, whose answer to
//! the last call is its saved state.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;

use egui::Context;
use pw_host::{Catalogue, NoticeLevel, StandardCommand, StateDir, Trust};
use pw_testing::{ModuleLibrary, ModulesDir};
use rstest::rstest;
use tempfile::TempDir;

use StandardCommand::{Find, Redo, SaveAs, Undo};

const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "shell.commands", "version": "^1.1" }],
    "contributes": {
        "commands": [
            { "id": "m.offer", "title": "O" },
            { "id": "m.offer-nothing", "title": "O" },
            { "id": "m.offer-copy", "title": "O" },
            { "id": "m.offer-other", "title": "O" },
            { "id": "m.open-copy", "title": "O" },
            { "id": "m.panic", "title": "P" }
        ],
        "panels": [
            { "id": "m.main", "title": "Main" },
            { "id": "m.copies", "title": "Copies", "many": true }
        ]
    } }"#;
/// A module with the panel that `m.offer-other` is about.
const PEER: &str = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 2,
    "contributes": { "panels": [{ "id": "peer.main", "title": "Peer" }] } }"#;

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    fn new(library: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new()
            .with_bundle("m", MANIFEST, library.path())
            .with_bundle("peer", PEER, library.path());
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

    fn run(&self, command: &str) {
        self.catalogue.run_command(&format!("m.{command}")).unwrap();
    }

    fn offered(&self, panel_id: &str) -> Vec<StandardCommand> {
        let all = [Undo, Redo, Find, SaveAs].into_iter();
        all.filter(|command| self.catalogue.can_run_in_panel(panel_id, *command))
            .collect()
    }

    /// The last answer or message that the module got.
    fn answer(&self) -> String {
        self.catalogue.save();
        fs::read_to_string(self.state.path().join("module-m.state")).unwrap()
    }
}

#[rstest]
#[case::egui_038(ModuleLibrary::build("crashy"))]
#[case::egui_035(ModuleLibrary::build_crashy_on_egui_035())]
fn run_in_panel____offered____reaches_the_module(#[case] library: ModuleLibrary) {
    let fixture = Fixture::new(&library);
    assert_eq!(fixture.offered("m.main"), []);

    fixture.run("offer");
    assert!(fixture.ctx.has_requested_repaint());
    fixture.catalogue.run_in_panel("m.main", Redo).unwrap();

    assert_eq!(fixture.offered("m.main"), [Undo, Redo, Find, SaveAs]);
    assert_eq!(fixture.answer(), "Redo in m.main");
}

#[test]
fn run_in_panel____not_offered_any_more____does_nothing() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run("offer");
    fixture.run("offer-nothing");

    fixture.catalogue.run_in_panel("m.main", Undo).unwrap();
    fixture
        .catalogue
        .run_in_panel("no.such-panel", Undo)
        .unwrap();

    assert_eq!(fixture.offered("m.main"), []);
    assert_eq!(fixture.answer(), "done");
}

#[test]
fn offer____panel_of_another_module____is_refused() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));

    fixture.run("offer-other");

    assert_eq!(fixture.answer(), "not found");
    assert_eq!(fixture.offered("peer.main"), []);
}

#[test]
fn offer____copy____ends_when_it_is_closed() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run("open-copy");
    fixture.run("offer-copy");
    assert_eq!(fixture.offered("m.copies#1"), [Undo, Redo, Find, SaveAs]);
    assert_eq!(fixture.offered("m.main"), []);

    fixture.catalogue.close_panel("m.copies#1");
    assert_eq!(fixture.offered("m.copies#1"), []);
    fixture.run("offer-copy");

    assert_eq!(fixture.answer(), "not found");
}

#[test]
fn module_fails____after_it_offered_commands____offers_nothing() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run("offer");

    fixture.catalogue.run_command("m.panic").unwrap_err();

    assert_eq!(fixture.offered("m.main"), []);
    fixture.catalogue.run_in_panel("m.main", Undo).unwrap();
}

#[test]
fn notify____for_a_panel____names_its_module() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));

    let warn = |panel| {
        fixture
            .catalogue
            .notify(panel, NoticeLevel::Warning, "It failed.")
    };
    warn("m.main");
    warn("no.such-panel");

    let notices = fixture.catalogue.notices();
    let modules: Vec<&str> = notices.iter().map(|n| n.module.as_str()).collect();
    assert_eq!(modules, ["m"]);
}
