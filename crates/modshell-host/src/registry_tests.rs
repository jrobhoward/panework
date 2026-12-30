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
    fn start_drag____arbitrary_bytes____is_taken_or_refused(bytes: Vec<u8>) {
        let registry = registry();
        registry.drags.set_drawing(Some((0, "p")));

        let code = registry.start_drag(0, &bytes);

        let is_valid = decode::<DragStart>(&bytes).is_ok();
        prop_assert_eq!(code == status::OK, is_valid);
    }
}
