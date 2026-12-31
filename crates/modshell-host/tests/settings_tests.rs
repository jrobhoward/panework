//! Settings pages of modules. The module is `crashy`, which draws them like its panels, and whose answer to the last call
//! is its saved state.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;

use egui::{Context, Pos2, RawInput, Rect, pos2, vec2};
use modshell_host::{Catalogue, HostError, Panel, StateDir, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir, click, meshes};
use rstest::rstest;
use tempfile::TempDir;

const PAGE: &str = "m.settings";

/// A module with a panel, a page and one command.
fn manifest(command: &str) -> String {
    format!(
        r#"{{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 1,
            "requires": [{{ "service": "shell.commands", "version": "^1.0" }}],
            "contributes": {{
                "commands": [{{ "id": "{command}", "title": "Command" }}],
                "panels": [{{ "id": "m.main", "title": "Main" }}],
                "settings": [{{ "id": "{PAGE}", "title": "Page" }}]
            }} }}"#
    )
}

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    fn new(command: &str) -> Self {
        let library = ModuleLibrary::build("crashy");
        let modules = ModulesDir::new().with_bundle("m", &manifest(command), library.path());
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

    /// What the module saves as its state, which is the answer to its last call.
    fn answer(&self) -> String {
        self.catalogue.save();
        fs::read_to_string(self.state.path().join("module-m.state")).unwrap()
    }

    /// Returns how many meshes the panel consists of.
    fn draw(&self, panel: &mut Panel) -> usize {
        let output = self.ctx.run_ui(RawInput::default(), |ui| panel.show(ui));
        let count = meshes(&output).len();
        output.drop_without_applying_deltas();
        count
    }
}

#[test]
fn create_page____in_the_manifest____loads_the_module_and_is_drawn() {
    let fixture = Fixture::new("m.none");
    assert!(!fixture.catalogue.is_loaded("m"));

    let mut page = fixture.catalogue.create_page(PAGE).unwrap();
    let meshes = fixture.draw(&mut page);

    assert!(fixture.catalogue.is_loaded("m"));
    assert!(meshes > 0);
    assert_eq!(page.error(), None);
}

#[test]
fn create_page____panel____is_unknown_and_loads_nothing() {
    let fixture = Fixture::new("m.none");
    let catalogue = &fixture.catalogue;

    let page = catalogue.create_page("m.main").err();
    let panel = catalogue.create_panel(PAGE).err();

    assert_eq!(page, Some(HostError::UnknownPanel("m.main".to_owned())));
    assert_eq!(panel, Some(HostError::UnknownPanel(PAGE.to_owned())));
    assert!(!catalogue.is_loaded("m"));
}

#[test]
fn show_panel____own_page____is_to_be_shown() {
    let fixture = Fixture::new("m.show-settings");

    fixture.catalogue.run_command("m.show-settings").unwrap();

    assert_eq!(fixture.answer(), "done");
    assert_eq!(fixture.catalogue.take_panels_to_show(), [PAGE]);
}

#[rstest]
#[case::page_of_another_module("x.show-settings")]
#[case::standard_commands_for_a_page("m.offer-settings")]
fn page____not_possible____module_hears_that_there_is_none(#[case] command: &str) {
    let fixture = Fixture::new(command);

    fixture.catalogue.run_command(command).unwrap();

    assert_eq!(fixture.answer(), "not found");
    assert!(fixture.catalogue.take_panels_to_show().is_empty());
}

#[test]
fn page____failed____so_did_the_panel_of_the_module() {
    let fixture = Fixture::new("m.panic");
    let mut page = fixture.catalogue.create_page(PAGE).unwrap();
    let mut panel = fixture.catalogue.create_panel("m.main").unwrap();
    fixture.draw(&mut page);

    assert!(fixture.catalogue.run_command("m.panic").is_err());
    fixture.draw(&mut page);
    fixture.draw(&mut panel);

    assert!(page.error().is_some());
    assert!(panel.error().is_some());
}

#[test]
fn page____fails_while_it_is_drawn____needs_no_more_space_than_before() {
    let fixture = Fixture::new("m.panic");
    let mut page = fixture.catalogue.create_page(PAGE).unwrap();
    let mut used = |events| {
        let mut used = Rect::NOTHING;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 300.0))),
            events,
            ..RawInput::default()
        };
        let output = fixture.ctx.run_ui(input, |ui| {
            page.show(ui);
            used = ui.min_rect();
        });
        output.drop_without_applying_deltas();
        (used, page.error().is_some())
    };
    let (before, _) = used(vec![]);

    // The button that makes it panic.
    let after = click(pos2(30.0, 35.0)).map(|event| used(vec![event]));

    let after: Vec<_> = after.into_iter().collect();
    let failed = after.iter().find(|(_, has_failed)| *has_failed);
    assert_eq!(failed.unwrap().0, before);
}
