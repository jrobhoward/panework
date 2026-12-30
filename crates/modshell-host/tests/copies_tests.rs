//! Panels that can be open several times, what modules say about their panels, and closing. The module is
//! `crashy`, whose answer to the last call is its saved state.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;

use egui::{Context, RawInput};
use modshell_host::{Catalogue, HostError, Panel, StateDir, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir};
use rstest::rstest;
use tempfile::TempDir;

const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 1,
    "contributes": {
        "commands": [
            { "id": "m.open-copy", "title": "O" },
            { "id": "m.show-copy", "title": "S" },
            { "id": "m.show-other", "title": "S" },
            { "id": "m.modify", "title": "M" },
            { "id": "m.reload", "title": "R" },
            { "id": "m.save-refuse", "title": "S" },
            { "id": "m.save-panic", "title": "S" },
            { "id": "m.save-later", "title": "S" }
        ],
        "panels": [
            { "id": "m.main", "title": "Main" },
            { "id": "m.copies", "title": "Copies", "many": true }
        ]
    } }"#;
const FIRST: &str = "m.copies#1";

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    fn new() -> Self {
        Self::with(&ModuleLibrary::build("crashy"))
    }

    fn with(library: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new().with_bundle("m", MANIFEST, library.path());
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

    /// Runs commands of the module.
    fn run(&self, commands: &[&str]) {
        for command in commands {
            let command = format!("m.{command}");
            self.catalogue.run_command(&command).unwrap();
        }
    }

    /// What the module saves as its state, which is the last answer or message that it got.
    fn answer(&self) -> String {
        self.catalogue.save();
        fs::read_to_string(self.state.path().join("module-m.state")).unwrap()
    }

    fn draw(&self, panel: &mut Panel) {
        let output = self.ctx.run_ui(RawInput::default(), |ui| panel.show(ui));
        output.drop_without_applying_deltas();
        assert_eq!(panel.error(), None);
    }
}

#[test]
fn open_panel____twice____gives_two_copies_to_show() {
    let fixture = Fixture::new();

    fixture.run(&["open-copy"]);
    assert_eq!(fixture.answer(), FIRST);
    fixture.run(&["open-copy"]);

    let catalogue = &fixture.catalogue;
    assert_eq!(catalogue.take_panels_to_show(), [FIRST, "m.copies#2"]);
    assert_eq!(catalogue.panel_title(FIRST), "Copies");
    assert!(catalogue.create_panel(FIRST).is_ok());
    let without_number = catalogue.create_panel("m.copies").err();
    assert_eq!(
        without_number,
        Some(HostError::UnknownPanel("m.copies".to_owned()))
    );
}

#[test]
fn open_panel____copy_from_an_earlier_run____gets_another_number() {
    let fixture = Fixture::new();
    fixture.catalogue.restore_panel(FIRST, "Before");

    fixture.run(&["open-copy"]);

    assert_eq!(fixture.answer(), "m.copies#2");
    assert_eq!(fixture.catalogue.panel_title(FIRST), "Before");
}

#[test]
fn show_panel____own_and_others____shows_only_its_own() {
    let fixture = Fixture::new();
    fixture.run(&["open-copy"]);
    assert_eq!(fixture.catalogue.take_panels_to_show(), [FIRST]);

    fixture.run(&["show-other"]);
    assert_eq!(fixture.answer(), "not found");
    assert!(fixture.catalogue.take_panels_to_show().is_empty());
    fixture.run(&["show-copy"]);

    assert_eq!(fixture.catalogue.take_panels_to_show(), [FIRST]);
}

#[test]
fn set_panel____modified____has_a_title_and_can_be_saved() {
    let fixture = Fixture::new();
    fixture.run(&["open-copy", "modify"]);
    assert_eq!(fixture.catalogue.panel_title(FIRST), "Changed");
    assert_eq!(fixture.catalogue.modified_panels(), [FIRST]);

    fixture.catalogue.save_panel(FIRST).unwrap();

    assert_eq!(fixture.answer(), "saved m.copies#1");
    assert_eq!(fixture.catalogue.panel_title(FIRST), "Saved");
    assert!(fixture.catalogue.modified_panels().is_empty());
}

#[test]
fn save_panel____refused____says_why_and_stays_modified() {
    let fixture = Fixture::new();
    fixture.run(&["open-copy", "modify", "save-refuse"]);

    let error = fixture.catalogue.save_panel(FIRST).unwrap_err().to_string();

    assert!(error.contains("refused on purpose"), "{error}");
    assert_eq!(fixture.catalogue.modified_panels(), [FIRST]);
    assert!(fixture.catalogue.problems().is_empty());
}

#[test]
fn save_panel____takes_longer____stays_modified_until_it_is_done() {
    let fixture = Fixture::new();
    fixture.run(&["open-copy", "modify", "save-later"]);

    fixture.catalogue.save_panel(FIRST).unwrap();
    assert_eq!(fixture.catalogue.modified_panels(), [FIRST]);
    fixture.run(&["reload"]);

    assert!(fixture.catalogue.modified_panels().is_empty());
}

#[test]
fn save_panel____module_panics____has_nothing_left_to_save() {
    let fixture = Fixture::new();
    fixture.run(&["open-copy", "modify", "save-panic"]);

    assert!(!fixture.catalogue.has_lost_changes(FIRST));
    assert!(fixture.catalogue.save_panel(FIRST).is_err());

    assert!(fixture.catalogue.modified_panels().is_empty());
    assert!(fixture.catalogue.has_lost_changes(FIRST));
    assert_eq!(fixture.catalogue.problems()[0].source, "m");
}

#[rstest]
#[case::egui_038(ModuleLibrary::build("crashy"))]
#[case::egui_035(ModuleLibrary::build_crashy_on_egui_035())]
fn close_panel____opened_again____starts_afresh(#[case] library: ModuleLibrary) {
    let fixture = Fixture::with(&library);
    let catalogue = &fixture.catalogue;
    fixture.run(&["open-copy", "modify"]);
    let mut panel = catalogue.create_panel(FIRST).unwrap();
    for _ in 0..3 {
        fixture.draw(&mut panel);
    }

    drop(panel);
    catalogue.close_panel(FIRST);
    assert_eq!(fixture.answer(), "closed m.copies#1");
    assert!(catalogue.modified_panels().is_empty());
    fixture.run(&["show-copy"]);
    assert_eq!(fixture.answer(), "not found");
    fixture.run(&["open-copy"]);

    // The module has to send its font again, or nothing could be drawn.
    assert_eq!(fixture.answer(), FIRST);
    assert_eq!(catalogue.panel_title(FIRST), "Copies");
    let mut panel = catalogue.create_panel(FIRST).unwrap();
    for _ in 0..3 {
        fixture.draw(&mut panel);
    }
    assert!(panel.frames() > 0);
}

#[test]
fn close_panel____module_not_loaded____is_loaded_and_told() {
    let fixture = Fixture::new();
    fixture.catalogue.restore_panel(FIRST, "Before");

    fixture.catalogue.close_panel(FIRST);

    assert_eq!(fixture.answer(), "closed m.copies#1");
}

#[test]
fn close_panel____exists_only_once____does_nothing() {
    let fixture = Fixture::new();

    fixture.catalogue.close_panel("m.main");
    fixture.catalogue.close_panel("m.copies");
    fixture.catalogue.close_panel("unknown#1");

    assert!(!fixture.catalogue.is_loaded("m"));
}

#[test]
fn close____module_loaded____is_told() {
    let fixture = Fixture::new();
    fixture.run(&["open-copy"]);

    fixture.catalogue.close();

    assert_eq!(fixture.answer(), "the shell closes");
}

#[test]
fn close____module_not_loaded____stays_unloaded() {
    let fixture = Fixture::new();

    fixture.catalogue.close();

    assert!(!fixture.catalogue.is_loaded("m"));
}
