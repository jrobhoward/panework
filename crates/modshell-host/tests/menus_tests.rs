//! Menus for what is selected, with commands of several modules. All of them are `crashy`. The steps of that module, in
//! `agreement_tests.rs`, show what is refused.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use egui::{Context, Event, Pos2, RawInput, Rect, pos2, vec2};
use modshell_host::{Catalogue, Panel, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir, secondary_button};
use rstest::rstest;

const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 1,
    "requires": [{ "service": "shell.menus", "version": "^1.0" }],
    "contributes": {
        "commands": [{ "id": "m.select", "title": "S" }, { "id": "m.needy", "title": "N", "needs": "crashy.text" },
            { "id": "m.panic", "title": "P" }],
        "context_menus": [{ "kind": "crashy.text", "command": "m.needy" }],
        "panels": [{ "id": "m.main", "title": "Main" }],
        "settings": [{ "id": "m.settings", "title": "Settings" }] } }"#;
/// Comes first in the directory. It knows the kind, but has never heard of the service.
const PEER: &str = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 1,
    "contributes": {
        "commands": [{ "id": "a.select", "title": "S" }, { "id": "a.needy", "title": "N", "needs": "other" }],
        "context_menus": [{ "kind": "crashy.text", "command": "a.needy" }],
        "panels": [{ "id": "a.main", "title": "Main" }] } }"#;
const MIDDLE: Pos2 = pos2(400.0, 300.0);

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    _modules: ModulesDir,
}

impl Fixture {
    fn new(library: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new()
            .with_bundle("a", PEER, library.path())
            .with_bundle("m", MANIFEST, library.path());
        let ctx = Context::default();
        Self {
            catalogue: Catalogue::scan(&ctx, modules.path(), Trust::Anyone, None),
            ctx,
            _modules: modules,
        }
    }

    fn run(&self, command_id: &str) {
        self.catalogue.run_command(command_id).unwrap();
    }

    fn frame(&self, panel: &mut Panel, event: Event) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events: vec![event],
            ..RawInput::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| panel.show(ui));
        output.textures_delta.clear();
    }

    fn right_click(&self, panel: &mut Panel) {
        for event in [
            Event::PointerMoved(MIDDLE),
            Event::PointerMoved(MIDDLE),
            secondary_button(MIDDLE, true),
            secondary_button(MIDDLE, false),
        ] {
            self.frame(panel, event);
        }
    }

    /// The commands in the open menu, with those of each module together.
    fn menu(&self) -> Option<Vec<Vec<String>>> {
        let menu = self.catalogue.context_menu()?;
        let groups = menu.groups.iter().map(|group| {
            let ids = group.iter().map(|command| command.id.clone());
            ids.collect()
        });
        Some(groups.collect())
    }
}

#[rstest]
#[case::egui_038(ModuleLibrary::build("crashy"))]
#[case::egui_035(ModuleLibrary::build_crashy_on_egui_035())]
fn right_click____selected____has_the_commands_of_all_modules(#[case] library: ModuleLibrary) {
    let fixture = Fixture::new(&library);
    let mut panel = fixture.catalogue.create_panel("m.main").unwrap();
    fixture.run("m.select");
    fixture.right_click(&mut panel);

    let menu = fixture.menu().unwrap();

    assert_eq!(menu, [["m.needy"], ["a.needy"]]);
    assert_eq!(fixture.catalogue.context_menu().unwrap().panel_id, "m.main");
    // It is listed all the same, like a command in any other menu.
    assert!(fixture.catalogue.can_run_command("m.needy"));
    assert!(!fixture.catalogue.can_run_command("a.needy"));
    fixture.catalogue.close_context_menu();
    assert_eq!(fixture.menu(), None);
}

#[test]
fn right_click____module_fails_afterwards____closes_the_menu() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    let mut panel = fixture.catalogue.create_panel("m.main").unwrap();
    fixture.run("m.select");
    fixture.right_click(&mut panel);
    assert!(fixture.menu().is_some());

    fixture.catalogue.run_command("m.panic").unwrap_err();
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.menu(), None);
}

#[test]
fn open_context_menu____selection____is_only_for_panels_of_its_module() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    assert!(!fixture.catalogue.open_context_menu("m.main"));

    // This module does not ask for menus, and its items have one all the same.
    fixture.run("a.select");

    assert!(!fixture.catalogue.open_context_menu("m.main"));
    assert!(!fixture.catalogue.open_context_menu("no.such-panel"));
    assert!(fixture.catalogue.open_context_menu("a.main"));
    assert_eq!(fixture.menu().unwrap(), [["a.needy"], ["m.needy"]]);
    fixture.run("m.select");
    assert_eq!(fixture.menu(), None);
    assert!(fixture.catalogue.open_context_menu("m.settings"));
}
