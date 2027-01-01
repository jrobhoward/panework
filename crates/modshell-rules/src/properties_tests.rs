#![allow(non_snake_case)]

use modshell_abi::encode;
use modshell_abi::message::{Selection, SelectionItem};
use rstest::rstest;

use super::*;

/// The modules are `a` and `b`, in this order.
fn manifests() -> Vec<ModuleManifest> {
    let modules = [
        r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 1, "contributes": { "properties": [
            { "id": "a.note", "kind": "note", "title": "Note" }, { "id": "a.text", "kind": "text", "title": "Text" }] } }"#,
        r#"{ "manifest_version": 1, "id": "b", "version": "1.0.0", "abi": 1, "contributes": { "properties": [
            { "id": "b.note", "kind": "note", "title": "Note" }, { "id": "b.more", "kind": "note", "title": "More" }] } }"#,
    ];
    let modules = modules.iter();
    modules
        .map(|json| ModuleManifest::parse(json.as_bytes()).unwrap())
        .collect()
}

#[rstest]
#[case::own_module_first(&["note"], &["b.note", "b.more", "a.note"])]
#[case::each_page_once(&["note", "note"], &["b.note", "b.more", "a.note"])]
#[case::page_of_another_module(&["text"], &["a.text"])]
#[case::several_kinds(&["text", "note"], &["b.note", "b.more", "a.note", "a.text"])]
#[case::unknown_kind(&["other"], &[])]
#[case::nothing(&[], &[])]
fn properties_pages____selected_in_b____are_those_for_its_kinds(
    #[case] kinds: &[&str],
    #[case] expected: &[&str],
) {
    let items = kinds.iter().map(|kind| SelectionItem {
        kind: (*kind).to_owned(),
        data: Vec::new(),
    });
    let items = items.collect();
    let selected = Selected::default();
    let selection = encode(&Selection { items }).unwrap();
    selected.set(1, &selection).unwrap();

    let manifests = manifests();
    let pages = properties_pages(&selected, manifests.iter());

    let ids: Vec<&str> = pages.iter().map(|page| page.id.as_str()).collect();
    assert_eq!(ids, expected);
}
