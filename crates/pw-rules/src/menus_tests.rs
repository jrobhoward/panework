#![allow(non_snake_case)]

use proptest::collection::vec;
use proptest::prelude::{any, proptest};
use pw_abi::message::{Selection, SelectionItem};
use pw_abi::{button, encode};
use rstest::rstest;

use super::*;

/// The modules are `a`, `b` and `c`, in this order.
fn manifests() -> Vec<ModuleManifest> {
    let modules = [
        r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 2, "contributes": {
            "commands": [{ "id": "a.one", "title": "One" }, { "id": "a.two", "title": "Two" }],
            "context_menus": [{ "kind": "note", "command": "a.two" }, { "kind": "note", "command": "a.one" },
                { "kind": "text", "command": "a.two" }] } }"#,
        r#"{ "manifest_version": 1, "id": "b", "version": "1.0.0", "abi": 2, "contributes": {
            "commands": [{ "id": "b.one", "title": "One" }],
            "context_menus": [{ "kind": "text", "command": "b.one" }] } }"#,
        r#"{ "manifest_version": 1, "id": "c", "version": "1.0.0", "abi": 2, "contributes": {
            "commands": [{ "id": "c.one", "title": "One", "needs": "other" }],
            "context_menus": [{ "kind": "note", "command": "c.one" }],
            "properties": [{ "id": "c.page", "kind": "text", "title": "Text" },
                { "id": "c.picture", "kind": "picture", "title": "Picture" }] } }"#,
    ];
    let modules = modules.iter();
    modules
        .map(|json| ModuleManifest::parse(json.as_bytes()).unwrap())
        .collect()
}

/// What module 1 has selected.
fn selected(kinds: &[&str]) -> Selected {
    let items = kinds.iter().map(|kind| SelectionItem {
        kind: (*kind).to_owned(),
        data: Vec::new(),
    });
    let items = items.collect();
    let selected = Selected::default();
    let selection = encode(&Selection { items }).unwrap();
    selected.set(1, &selection).unwrap();
    selected
}

fn call(method: &str, payload: &[u8]) -> ServiceCall {
    ServiceCall {
        caller: "a".to_owned(),
        service: SERVICE.to_owned(),
        method: method.to_owned(),
        payload: payload.to_owned(),
    }
}

fn drawing(was_clicked: bool) -> Option<Drawing> {
    let panel_id = "b.main".to_owned();
    Some(Drawing {
        panel_id,
        was_clicked,
    })
}

/// Module 1 asks for a menu, in answer to a click.
fn show(menus: &ContextMenus, kinds: &[&str]) -> Result<bool, Refusal> {
    let show = call(SHOW, b"");
    let manifests = manifests();
    menus.call(1, &show, drawing(true), &selected(kinds), manifests.iter())
}

/// The IDs of the commands, with those of each module in a list.
fn groups(menus: &ContextMenus) -> Vec<Vec<String>> {
    let menu = menus.get();
    let groups = menu.iter().flat_map(|menu| &menu.groups);
    groups
        .map(|commands| commands.iter().map(|command| command.id.clone()).collect())
        .collect()
}

#[rstest]
#[case::own_module_first_and_each_command_once(&["text", "note"], &[&["b.one"][..], &["a.two", "a.one"], &["c.one"]])]
#[case::one_kind(&["text"], &[&["b.one"][..], &["a.two"]])]
#[case::module_without_a_command(&["note"], &[&["a.two", "a.one"][..], &["c.one"]])]
fn call____selected_items____have_the_commands_of_all_modules(
    #[case] kinds: &[&str],
    #[case] expected: &[&[&str]],
) {
    let menus = ContextMenus::default();

    assert_eq!(show(&menus, kinds), Ok(true));

    assert_eq!(groups(&menus), expected);
    assert_eq!(menus.get().unwrap().panel_id, "b.main");
}

#[test]
fn call____menu_is_open____takes_its_place() {
    let menus = ContextMenus::default();
    show(&menus, &["text"]).unwrap();
    let first = menus.get().unwrap();

    assert_eq!(show(&menus, &["note"]), Ok(true));
    assert_ne!(menus.get().unwrap().id, first.id);

    // There is no command for this. The old menu must not stay, since it is for something else.
    assert_eq!(show(&menus, &["unknown"]), Ok(true));
    assert_eq!(menus.get(), None);
    assert_eq!(show(&menus, &["unknown"]), Ok(false));
}

#[rstest]
#[case::not_drawing(None, &["text"], status::NOT_FOUND)]
#[case::no_click(drawing(false), &["text"], status::PROVIDER_FAILED)]
#[case::nothing_selected(drawing(true), &[], status::NOT_SELECTED)]
fn call____not_possible_now____is_refused(
    #[case] drawing: Option<Drawing>,
    #[case] kinds: &[&str],
    #[case] code: i32,
) {
    let menus = ContextMenus::default();
    let show = call(SHOW, b"");

    let result = menus.call(1, &show, drawing, &selected(kinds), manifests().iter());

    assert_eq!(result.unwrap_err().code, code);
    assert_eq!(menus.get(), None);
}

#[test]
fn open____selected_in_another_module____is_refused() {
    let menus = ContextMenus::default();

    let result = menus.open(0, "a.main", &selected(&["text"]), manifests().iter());

    assert_eq!(result.unwrap_err().code, status::NOT_SELECTED);
}

#[test]
fn module_failed____own_or_other____closes_only_its_own() {
    let menus = ContextMenus::default();
    show(&menus, &["text"]).unwrap();

    assert!(!menus.module_failed(0));
    assert!(menus.get().is_some());

    assert!(menus.module_failed(1));
    assert_eq!(menus.get(), None);
}

#[test]
fn is_click____events____are_those_of_buttons() {
    let button = UiEvent::PointerButton {
        pos: [0.0; 2],
        button: button::SECONDARY,
        pressed: false,
        modifiers: 0,
    };

    assert!(is_click(&button));
    assert!(!is_click(&UiEvent::PointerMoved([0.0; 2])));
    assert!(!is_click(&UiEvent::Text("a".to_owned())));
}

proptest! {
    #[test]
    fn call____arbitrary____never_panics(method: String, payload in vec(any::<u8>(), 0..8)) {
        let menus = ContextMenus::default();
        let selected = selected(&["text"]);

        let result = menus.call(1, &call(&method, &payload), drawing(true), &selected, manifests().iter());

        // The only call that is possible has no data.
        assert_eq!(result.is_ok(), method == SHOW && payload.is_empty());
    }

    #[test]
    fn call____arbitrary_data____is_refused(payload in vec(any::<u8>(), 1..8)) {
        let menus = ContextMenus::default();
        let selected = selected(&["text"]);

        let result = menus.call(1, &call(SHOW, &payload), drawing(true), &selected, manifests().iter());

        assert_eq!(result.unwrap_err().code, status::PROVIDER_FAILED);
    }
}

#[rstest]
#[case::beside_commands(&["text"], 2, true)]
#[case::only_commands(&["note"], 2, false)]
#[case::nothing_else(&["picture"], 0, true)]
fn call____page_with_properties____menu_leads_to_it(
    #[case] kinds: &[&str],
    #[case] expected_groups: usize,
    #[case] expected: bool,
) {
    let menus = ContextMenus::default();

    assert_eq!(show(&menus, kinds), Ok(true));

    let menu = menus.get().unwrap();
    assert_eq!(menu.groups.len(), expected_groups);
    assert_eq!(menu.has_properties, expected);
}
