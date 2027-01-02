#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;
use serde_json::{Value, json};

use super::*;

fn valid() -> Value {
    json!({
        "manifest_version": 1,
        "id": "com.example.search",
        "version": "0.1.0",
        "abi": 2,
        "start": true,
        "requires": [{ "service": "notes.store", "version": "^1.0" }],
        "provides": [{ "service": "search.query", "version": "1.0.0" }],
        "contributes": {
            "commands": [
                { "id": "search.open", "title": "Search notes", "panel": "search.results",
                  "needs": "notes.note", "shortcut": "Mod+Shift+F" }
            ],
            "menus": [{ "path": "Edit/Find", "command": "search.open" }],
            "context_menus": [{ "kind": "notes.note", "command": "search.open" }],
            "panels": [{ "id": "search.results", "title": "Search", "dock": "bottom" }],
            "settings": [{ "id": "search.settings", "title": "Search" }],
            "properties": [{ "id": "search.note", "kind": "notes.note", "title": "Found" }],
            "docs": [{ "title": "How to search", "file": "search.md" }],
            "files": [{ "title": "Results", "extensions": ["found", "found.gz"] }]
        }
    })
}

fn parse(json: &Value) -> Result<ModuleManifest, ManifestError> {
    ModuleManifest::parse(json.to_string().as_bytes())
}

#[test]
fn parse____valid____returns_contents() {
    let manifest = parse(&valid()).unwrap();

    let contributes = &manifest.contributes;
    assert_eq!(manifest.id, "com.example.search");
    assert!(manifest.start);
    assert!(manifest.requires[0].version.matches(&Version::new(1, 4, 0)));
    assert_eq!(contributes.panels[0].dock, Dock::Bottom);
    assert!(!contributes.panels[0].open);
    assert_eq!(contributes.commands[0].needs.as_deref(), Some("notes.note"));
    let shortcut = contributes.commands[0].shortcut.as_ref();
    assert_eq!(shortcut.unwrap().to_string(), "Mod+Shift+F");
    assert!(contributes.menus[0].parts().eq(["Edit", "Find"]));
    assert_eq!(contributes.context_menus[0].kind, "notes.note");
    assert_eq!(contributes.context_menus[0].command, "search.open");
    assert_eq!(contributes.settings[0].id, "search.settings");
    assert_eq!(contributes.settings[0].title, "Search");
    assert_eq!(contributes.properties[0].id, "search.note");
    assert_eq!(contributes.properties[0].kind, "notes.note");
    assert_eq!(contributes.properties[0].title, "Found");
    assert_eq!(contributes.docs[0].title, "How to search");
    assert_eq!(contributes.docs[0].file, "search.md");
    assert_eq!(contributes.files[0].title, "Results");
    assert_eq!(contributes.files[0].extensions, ["found", "found.gz"]);
}

#[test]
fn parse____only_required_fields____is_accepted() {
    let json = json!({ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 2 });

    let manifest = parse(&json).unwrap();

    assert_eq!(manifest.contributes, Contributions::default());
    assert!(!manifest.start);
}

#[test]
fn parse____unknown_fields____are_ignored() {
    let mut json = valid();
    json["later"] = json!({ "a": [1] });
    json["contributes"]["panels"][0]["icon"] = json!("lens");

    assert_eq!(parse(&json), parse(&valid()));
}

#[test]
fn parse____later_format____names_the_version() {
    let json = json!({ "manifest_version": 2, "id": ["other", "type"] });

    assert_eq!(parse(&json), Err(ManifestError::UnsupportedVersion(2)));
}

#[rstest]
#[case::empty_id("/id", json!(""), "module ID")]
#[case::id_with_slash("/id", json!("a/b"), "module ID")]
#[case::long_id("/id", json!("a".repeat(129)), "module ID")]
#[case::blank_title("/contributes/panels/0/title", json!(" "), "title")]
#[case::line_break("/contributes/commands/0/title", json!("a\nb"), "title")]
#[case::shortcut("/contributes/commands/0/shortcut", json!("Ctrl+F"), "\"Ctrl+F\" must be")]
#[case::shortcut_of_another_type("/contributes/commands/0/shortcut", json!(["F1"]), "invalid type")]
#[case::page_without_id("/contributes/settings/0/id", json!(""), "panel")]
#[case::page_without_title("/contributes/settings/0/title", json!(""), "title")]
#[case::page_like_a_panel("/contributes/settings/0/id", json!("search.results"), "listed twice")]
#[case::service_of_the_shell(
    "/provides/0/service",
    json!("shell.dialogs"),
    "for the shell itself"
)]
#[case::service_of_the_shell_in_capitals(
    "/provides/0/service",
    json!("Shell.other"),
    "for the shell itself"
)]
#[case::unknown_command("/contributes/menus/0/command", json!("x"), "does not have")]
#[case::unknown_panel("/contributes/commands/0/panel", json!("x"), "does not have")]
#[case::needs_nothing("/contributes/commands/0/needs", json!(""), "needed item")]
#[case::menu_without_item("/contributes/menus/0/path", json!("Edit"), "2 to 5 parts")]
#[case::empty_menu_part("/contributes/menus/0/path", json!("Edit//Find"), "menu")]
#[case::deep_menu("/contributes/menus/0/path", json!("a/b/c/d/e/f"), "2 to 5 parts")]
#[case::context_menu_for_nothing("/contributes/context_menus/0/kind", json!(""), "item ID")]
#[case::unknown_command_in_a_context_menu(
    "/contributes/context_menus/0/command",
    json!("x"),
    "the menu for notes.note runs the command \"x\", which the module does not have"
)]
#[case::repeated_context_menu(
    "/contributes/context_menus",
    json!([{ "kind": "k", "command": "search.open" }, { "kind": "k", "command": "search.open" }]),
    "listed twice in the menu for k"
)]
#[case::properties_of_nothing("/contributes/properties/0/kind", json!("a b"), "item ID")]
#[case::properties_without_title("/contributes/properties/0/title", json!(" "), "title")]
#[case::properties_with_the_id_of_a_settings_page(
    "/contributes/properties/0/id",
    json!("search.settings"),
    "listed twice"
)]
#[case::document_without_title("/contributes/docs/0/title", json!(""), "title")]
#[case::document_elsewhere("/contributes/docs/0/file", json!("../search.md"), "document ID")]
#[case::document_of_another_kind("/contributes/docs/0/file", json!("module.json"), "end with .md")]
#[case::repeated_document(
    "/contributes/docs",
    json!([{ "title": "A", "file": "a.md" }, { "title": "B", "file": "a.md" }]),
    "listed twice"
)]
#[case::files_without_title("/contributes/files/0/title", json!(""), "title")]
#[case::files_without_extensions("/contributes/files/0/extensions", json!([]), "no extensions")]
#[case::extension_with_a_dot("/contributes/files/0/extensions/0", json!(".txt"), "not begin with")]
#[case::empty_extension("/contributes/files/0/extensions/0", json!(""), "the extension \"\"")]
#[case::extension_as_a_pattern("/contributes/files/0/extensions/0", json!("*.txt"), "must be")]
#[case::long_extension("/contributes/files/0/extensions/0", json!("a".repeat(21)), "1 to 20")]
#[case::bad_version("/version", json!("one"), "can't be read")]
#[case::unknown_dock("/contributes/panels/0/dock", json!("top"), "can't be read")]
#[case::repeated_panel(
    "/contributes/panels",
    json!([{ "id": "p", "title": "P" }, { "id": "p", "title": "Q" }]),
    "listed twice"
)]
fn parse____bad_value____says_what_is_wrong(
    #[case] pointer: &str,
    #[case] value: Value,
    #[case] expected: &str,
) {
    let mut json = valid();
    *json.pointer_mut(pointer).unwrap() = value;
    if pointer == "/contributes/panels" {
        json["contributes"]["commands"][0]["panel"] = Value::Null;
    }

    let error = parse(&json).unwrap_err().to_string();

    assert!(error.contains(expected), "{error}");
}

#[test]
fn parse____panel_with_copies_used_like_a_single_one____says_what_is_wrong() {
    let mut shown = valid();
    shown["contributes"]["panels"][0]["many"] = json!(true);
    let mut open = shown.clone();
    open["contributes"]["commands"][0]["panel"] = Value::Null;
    assert!(parse(&open).unwrap().contributes.panels[0].many);
    open["contributes"]["panels"][0]["open"] = json!(true);

    let shown = parse(&shown).unwrap_err().to_string();
    let open = parse(&open).unwrap_err().to_string();

    assert!(shown.contains("can't show the panel"), "{shown}");
    assert!(open.contains("can't be open from the start"), "{open}");
}

#[test]
fn describes____single_panel____is_only_its_own_id() {
    let panel = &parse(&valid()).unwrap().contributes.panels[0];

    assert!(panel.describes("search.results"));
    assert!(!panel.describes("search.results#1"));
    assert!(!panel.describes("search"));
}

#[rstest]
#[case("search.results#1", true)]
#[case("search.results#4294967295", true)]
#[case::no_number("search.results", false)]
#[case::empty("search.results#", false)]
#[case::zero("search.results#0", false)]
#[case::leading_zero("search.results#01", false)]
#[case::sign("search.results#+1", false)]
#[case::too_large("search.results#4294967296", false)]
#[case::longer_id("search.results2#1", false)]
#[case::two_numbers("search.results#1#1", false)]
fn describes____panel_with_copies____is_each_id_with_a_number(
    #[case] id: &str,
    #[case] expected: bool,
) {
    let mut json = valid();
    json["contributes"]["commands"][0]["panel"] = Value::Null;
    json["contributes"]["panels"][0]["many"] = json!(true);
    let panel = &parse(&json).unwrap().contributes.panels[0];

    assert_eq!(panel.describes(id), expected);
    assert!(panel.describes(&panel.copy_id(7)));
}

#[rstest]
#[case::one_of_the_kind(&["found"], "a.found", Some(Fit::Kind))]
#[case::capitals(&["found"], "A.FOUND", Some(Fit::Kind))]
#[case::capitals_in_the_manifest(&["Found"], "a.found", Some(Fit::Kind))]
#[case::two_parts(&["tar.gz"], "a.b.tar.gz", Some(Fit::Kind))]
#[case::no_name_before_the_dot(&["gitignore"], ".gitignore", Some(Fit::Kind))]
#[case::no_dot(&["found"], "found", None)]
#[case::within_a_longer_one(&["md"], "a.cmd", None)]
#[case::other_kind(&["found"], "a.txt", None)]
#[case::all_files(&["*"], "a", Some(Fit::Any))]
#[case::all_files_and_the_kind(&["*", "txt"], "a.txt", Some(Fit::Kind))]
fn opens____each_name____is_as_the_manifest_says(
    #[case] extensions: &[&str],
    #[case] file_name: &str,
    #[case] expected: Option<Fit>,
) {
    let mut json = valid();
    json["contributes"]["files"][0]["extensions"] = json!(extensions);

    let manifest = parse(&json).unwrap();

    assert_eq!(manifest.opens(file_name), expected);
    assert!(Fit::Kind > Fit::Any);
}

proptest! {
    #[test]
    fn parse____arbitrary_bytes____does_not_panic(bytes: Vec<u8>) {
        let _ = ModuleManifest::parse(&bytes);
    }

    #[test]
    fn parse____arbitrary_strings____does_not_panic(id: String, title: String, path: String) {
        let mut json = valid();
        json["id"] = id.into();
        json["contributes"]["panels"][0]["title"] = title.into();
        json["contributes"]["files"][0]["extensions"][0] = path.clone().into();
        json["contributes"]["menus"][0]["path"] = path.into();

        let _ = parse(&json);
    }
}
