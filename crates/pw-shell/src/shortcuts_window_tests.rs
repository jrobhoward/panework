#![allow(non_snake_case)]

use std::collections::BTreeMap;

use pw_host::Trust;
use pw_testing::ModulesDir;

use super::*;
use crate::shortcuts::own;

const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "contributes": { "commands": [
        { "id": "m.a", "title": "Paint", "shortcut": "Mod+T" },
        { "id": "m.b", "title": "Without keys" },
        { "id": "m.c", "title": "Refused", "shortcut": "Mod+C" }
    ] } }"#;

#[test]
fn new____shell_and_module____lists_every_shortcut_once() {
    let ctx = Context::default();
    let modules = ModulesDir::new().with_broken_library("m", MANIFEST);
    let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, None);
    let shortcuts = Shortcuts::new(catalogue.manifests(), &BTreeMap::new());

    let window = ShortcutsWindow::new(&ctx, &catalogue, &shortcuts);

    let [shell, module] = &window.groups[..] else {
        panic!("there should be two groups: {:?}", window.groups);
    };
    assert_eq!(module.title, "m");
    let paint = shortcuts
        .text(&ctx, &Action::RunCommand("m.a".to_owned()))
        .unwrap();
    assert_eq!(module.rows, [("Paint".to_owned(), paint)]);
    for (keys, _) in own() {
        let keys = ctx.format_shortcut(&keys);
        let rows = shell.rows.iter();
        let found = rows.filter(|(_, all)| all.split(", ").any(|one| one == keys));
        assert_eq!(found.count(), 1, "{keys} in {:?}", shell.rows);
    }
}
