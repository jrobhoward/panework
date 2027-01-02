#![allow(non_snake_case)]

use pw_rules::shell_services;
use rstest::rstest;

use super::*;

/// A module in the file `<file>.rbp` that needs and has services.
fn module(file: &str, id: &str, requires: &[&str], provides: &[&str]) -> FoundModule {
    let list = |services: &[&str], version: &str| {
        let services = services
            .iter()
            .map(|service| format!(r#"{{ "service": "{service}", "version": "{version}" }}"#));
        services.collect::<Vec<_>>().join(",")
    };
    let (requires, provides) = (list(requires, "^1.0"), list(provides, "1.0.0"));
    let json = format!(
        r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 2,
            "requires": [{requires}], "provides": [{provides}] }}"#
    );
    FoundModule {
        file: format!("{file}.rbp"),
        manifest: ModuleManifest::parse(json.as_bytes()).map_err(|error| error.to_string()),
    }
}

fn off(ids: &[&str]) -> Choices {
    Choices {
        off: ids.iter().map(|id| (*id).to_owned()).collect(),
        ..Choices::default()
    }
}

fn waits(module: &str) -> Usage {
    Usage::Waits {
        module: module.to_owned(),
    }
}

/// `source` has what `tags` needs, and `chart` needs `tags`.
fn chain() -> [FoundModule; 4] {
    [
        module("chart", "chart", &["tags.list"], &[]),
        module("notes", "notes", &[], &[]),
        module("source", "source", &[], &["source.values"]),
        module("tags", "tags", &["source.values"], &["tags.list"]),
    ]
}

#[test]
fn arrange____nothing_chosen____uses_all_in_order_of_their_needs() {
    let (usages, order) = arrange(&chain(), &Choices::default(), &shell_services());

    assert_eq!(usages, [const { Usage::Used }; 4]);
    assert_eq!(order, [2, 3, 0, 1]);
}

#[test]
fn arrange____needed_module_off____others_wait_for_that_one() {
    let (usages, order) = arrange(&chain(), &off(&["source"]), &shell_services());

    let expected = [waits("source"), Usage::Used, Usage::Off, waits("source")];
    assert_eq!(usages, expected);
    assert_eq!(order, [1]);
}

#[test]
fn arrange____service_of_nobody____is_a_mistake_and_not_waiting() {
    let found = [
        module("a", "a", &["nobody.has-it"], &[]),
        module("b", "b", &[], &[]),
    ];

    let (usages, _) = arrange(&found, &off(&["b"]), &shell_services());

    assert!(matches!(
        usages[0],
        Usage::Rejected(Rejection::MissingService { .. })
    ));
}

#[test]
fn arrange____owner_of_a_service_off____another_one_has_it() {
    let found = [
        module("a", "a", &[], &["x.values"]),
        module("b", "b", &[], &["x.values"]),
        module("user", "user", &["x.values"], &[]),
    ];
    let services = shell_services();

    let (both, _) = arrange(&found, &Choices::default(), &services);
    let (without_a, order) = arrange(&found, &off(&["a"]), &services);

    assert!(matches!(
        both[1],
        Usage::Rejected(Rejection::Duplicate { .. })
    ));
    assert_eq!(without_a, [Usage::Off, Usage::Used, Usage::Used]);
    assert_eq!(order, [1, 2]);
}

#[rstest]
#[case::not_chosen(None, true)]
#[case::first(Some("new.rbp"), true)]
#[case::second(Some("old.rbp"), false)]
#[case::gone(Some("other.rbp"), true)]
fn arrange____module_in_two_files____uses_the_chosen_one(
    #[case] chosen: Option<&str>,
    #[case] uses_first: bool,
) {
    let found = [
        module("new", "a", &[], &[]),
        module("old", "a", &[], &[]),
        module("other", "b", &[], &[]),
    ];
    let mut choices = Choices::default();
    if let Some(file) = chosen {
        choices.files.insert("a".to_owned(), file.to_owned());
    }

    let (usages, order) = arrange(&found, &choices, &shell_services());

    assert_eq!(order.contains(&0), uses_first);
    assert_eq!(order.contains(&1), !uses_first);
    assert_eq!(order.len(), 2);
    let is_other = |usage: &Usage| matches!(usage, Usage::OtherFile { .. });
    assert_eq!(is_other(&usages[0]), !uses_first);
}
