#![allow(non_snake_case)]

use modshell_abi::message::SelectionItem;
use proptest::prelude::*;

use super::*;

/// Two modules that are not loaded.
fn registry() -> Rc<Registry> {
    let entries = ["a", "b"].map(|id| {
        let json =
            format!(r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1 }}"#);
        Entry::new(
            ModuleManifest::parse(json.as_bytes()).unwrap(),
            PathBuf::new(),
        )
    });
    Registry::new(
        Context::default(),
        Trust::Anyone,
        None,
        entries.into(),
        vec![],
    )
}

fn selection(size: usize) -> Vec<u8> {
    let item = SelectionItem {
        kind: "a.b".to_owned(),
        data: vec![0; size],
    };
    encode(&Selection { items: vec![item] }).unwrap()
}

#[test]
fn set_selection____too_large____keeps_the_one_before() {
    let registry = registry();
    assert_eq!(registry.set_selection(0, &selection(3)), status::OK);
    let before = registry.selection.borrow().clone();

    let code = registry.set_selection(1, &selection(MAX_SELECTION_SIZE));

    assert_eq!(code, status::INTERNAL);
    assert_eq!(*registry.selection.borrow(), before);
}

/// A module that is not loaded, with a panel that exists once and one that can be open several times.
fn registry_with_panels() -> Rc<Registry> {
    let json = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 1, "contributes": {
        "panels": [{ "id": "one", "title": "One" }, { "id": "many", "title": "Many", "many": true }] } }"#;
    let manifest = ModuleManifest::parse(json.as_bytes()).unwrap();
    let entries = vec![Entry::new(manifest, PathBuf::new())];
    Registry::new(Context::default(), Trust::Anyone, None, entries, vec![])
}

#[test]
fn open_panel____not_one_with_copies____is_not_found() {
    let registry = registry_with_panels();

    for id in ["one", "many#1", "other", ""] {
        assert_eq!(registry.open_panel(0, id), Err(status::NOT_FOUND), "{id}");
    }

    assert_eq!(registry.open_panel(0, "many").as_deref(), Ok("many#1"));
    assert_eq!(registry.take_panels_to_show(), ["many#1"]);
}

#[test]
fn open_panel____in_every_frame____stops_at_the_limit() {
    let registry = registry_with_panels();

    let codes: Vec<_> = (0..101).map(|_| registry.open_panel(0, "many")).collect();

    assert!(codes[99].is_ok());
    assert_eq!(codes[100], Err(status::INTERNAL));
}

#[test]
fn show_panel____copy_is_not_open____is_not_found() {
    let registry = registry_with_panels();

    assert_eq!(registry.show_panel(0, "many#1"), status::NOT_FOUND);
    assert_eq!(registry.show_panel(0, "many"), status::NOT_FOUND);
    assert_eq!(registry.show_panel(0, "one"), status::OK);
}

#[test]
fn set_panel____copy_is_not_open____is_not_found() {
    let registry = registry_with_panels();
    let state = |panel_id: &str| {
        let state = PanelState {
            panel_id: panel_id.to_owned(),
            title: "T".to_owned(),
            modified: true,
        };
        encode(&state).unwrap()
    };

    assert_eq!(registry.set_panel(0, &state("many#1")), status::NOT_FOUND);
    assert_eq!(registry.set_panel(0, &state("one")), status::OK);

    assert_eq!(registry.panel_states.modified(), ["one"]);
    // The module is not loaded, so there is nothing that it could save.
    assert!(registry.modified_panels().is_empty());
}

proptest! {
    #[test]
    fn set_selection____arbitrary_bytes____is_taken_or_refused(bytes: Vec<u8>) {
        let registry = registry();

        let code = registry.set_selection(0, &bytes);

        if decode::<Selection>(&bytes).is_ok() {
            prop_assert_eq!(code, status::OK);
        } else {
            prop_assert_eq!(code, status::INTERNAL);
            prop_assert!(!registry.selection_changed.get());
        }
        registry.deliver_changes();
    }

    #[test]
    fn requests____arbitrary_bytes____are_refused(bytes: Vec<u8>) {
        let registry = registry_with_panels();

        prop_assert!(registry.request_service(0, &bytes).is_err());
        prop_assert_ne!(registry.answer(0, &bytes), status::OK);
    }

    #[test]
    fn set_panel____arbitrary_bytes____is_taken_or_refused(bytes: Vec<u8>, title: String) {
        let registry = registry_with_panels();

        prop_assert_ne!(registry.set_panel(0, &bytes), status::OK);
        let panel_id = "one".to_owned();
        let state = encode(&PanelState { panel_id, title, modified: true }).unwrap();
        prop_assert_eq!(registry.set_panel(0, &state), status::OK);

        let title = registry.panel_states.title("one").unwrap_or_default();
        prop_assert!(title.chars().count() <= 61);
        prop_assert!(!title.contains(char::is_control));
    }

    #[test]
    fn start_drag____arbitrary_bytes____is_taken_or_refused(bytes: Vec<u8>) {
        let registry = registry();
        registry.drags.set_drawing(Some((0, "p")));

        let code = registry.start_drag(0, &bytes);

        let is_valid = decode::<DragStart>(&bytes).is_ok();
        prop_assert_eq!(code == status::OK, is_valid);
    }
}
