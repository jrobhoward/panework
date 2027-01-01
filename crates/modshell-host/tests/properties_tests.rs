//! Pages with the properties of what is selected. Both modules are `crashy`, which draws such a page like its panels.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use egui::{Context, Event, Pos2, RawInput, Rect, pos2, vec2};
use modshell_host::{Catalogue, Panel, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir, click};
use rstest::rstest;

/// Selects things, and has a page for them.
const SELECTING: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 1,
    "contributes": {
        "commands": [{ "id": "m.select", "title": "S" }, { "id": "m.deselect", "title": "D" },
            { "id": "m.show-properties", "title": "P" }],
        "panels": [{ "id": "m.main", "title": "Main" }],
        "properties": [{ "id": "m.properties", "kind": "crashy.text", "title": "Own" }] } }"#;
/// Comes first in the directory. It has a page for what the other module selects.
const OTHER: &str = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 1,
    "contributes": { "properties": [{ "id": "a.text", "kind": "crashy.text", "title": "Text" },
        { "id": "a.other", "kind": "crashy.other", "title": "Other" }] } }"#;
/// The button that makes the module panic.
const CRASH: Pos2 = pos2(30.0, 35.0);

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    _modules: ModulesDir,
}

impl Fixture {
    fn new(library: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new()
            .with_bundle("a", OTHER, library.path())
            .with_bundle("m", SELECTING, library.path());
        let ctx = Context::default();
        Self {
            catalogue: Catalogue::scan(&ctx, modules.path(), Trust::Anyone, None),
            ctx,
            _modules: modules,
        }
    }

    fn run(&self, command_id: &str) {
        self.catalogue.run_command(command_id).unwrap();
        self.catalogue.deliver_changes();
    }

    /// The IDs of the pages for what is selected.
    fn pages(&self) -> Vec<&str> {
        let pages = self.catalogue.properties_pages().into_iter();
        pages.map(|page| page.id.as_str()).collect()
    }

    fn frame(&self, page: &mut Panel, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..RawInput::default()
        };
        let output = self.ctx.run_ui(input, |ui| page.show(ui));
        output.drop_without_applying_deltas();
    }

    /// Goes on until the page is not drawn any more.
    fn settle(&self, page: &mut Panel) {
        for _ in 0..30 {
            self.frame(page, vec![]);
        }
    }
}

#[rstest]
#[case::egui_038(ModuleLibrary::build("crashy"))]
#[case::egui_035(ModuleLibrary::build_crashy_on_egui_035())]
fn properties_pages____selected____are_drawn_again_when_that_changes(
    #[case] library: ModuleLibrary,
) {
    let fixture = Fixture::new(&library);
    assert!(fixture.pages().is_empty());
    assert!(!fixture.catalogue.is_loaded("a"));

    fixture.run("m.select");

    assert_eq!(fixture.pages(), ["m.properties", "a.text"]);
    assert!(!fixture.catalogue.is_loaded("a"));
    let mut page = fixture.catalogue.create_page("a.text").unwrap();
    fixture.settle(&mut page);
    let frames = page.frames();
    fixture.frame(&mut page, vec![]);
    assert_eq!(page.frames(), frames);
    fixture.run("m.deselect");
    fixture.frame(&mut page, vec![]);
    assert!(page.frames() > frames);
    assert!(fixture.pages().is_empty());
}

#[test]
fn page____panics____others_go_on() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run("m.select");
    let mut page = fixture.catalogue.create_page("a.text").unwrap();
    let mut other = fixture.catalogue.create_page("m.properties").unwrap();
    fixture.settle(&mut page);

    for event in click(CRASH) {
        fixture.frame(&mut page, vec![event]);
    }
    fixture.settle(&mut other);

    assert!(page.error().is_some());
    assert_eq!(other.error(), None);
    // The user still finds out why.
    assert_eq!(fixture.pages(), ["m.properties", "a.text"]);
}

#[test]
fn show_panel____page_with_properties____is_to_be_shown() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));

    fixture.run("m.show-properties");

    assert_eq!(fixture.catalogue.take_panels_to_show(), ["m.properties"]);
}
