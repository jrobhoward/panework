#![allow(non_snake_case)]

use proptest::collection::vec;
use proptest::prelude::*;
use rstest::rstest;
use semver::Version;
use serde_json::json;

use super::*;

/// With a shell that provides nothing itself.
fn resolve<T>(modules: Vec<(ModuleManifest, T)>) -> Resolution<T> {
    super::resolve(modules, &[])
}

/// A module that provides a service with its own name.
fn module(id: &str, requires: &[(&str, &str)]) -> (ModuleManifest, ()) {
    let requires: Vec<_> = requires
        .iter()
        .map(|(service, version)| json!({ "service": service, "version": version }))
        .collect();
    let json = json!({
        "manifest_version": 1, "id": id, "version": "1.0.0", "abi": 2,
        "requires": requires,
        "provides": [{ "service": id, "version": "1.2.0" }],
    });
    let manifest = ModuleManifest::parse(json.to_string().as_bytes()).unwrap();
    (manifest, ())
}

fn with_panel(id: &str, panel: &str) -> (ModuleManifest, ()) {
    let json = json!({
        "manifest_version": 1, "id": id, "version": "1.0.0", "abi": 2,
        "contributes": { "panels": [{ "id": panel, "title": "Panel" }] },
    });
    let manifest = ModuleManifest::parse(json.to_string().as_bytes()).unwrap();
    (manifest, ())
}

fn with_page(id: &str, page: &str) -> (ModuleManifest, ()) {
    with_contributions(id, json!({ "settings": [{ "id": page, "title": "Page" }] }))
}

fn with_contributions(id: &str, contributes: serde_json::Value) -> (ModuleManifest, ()) {
    let json = json!({
        "manifest_version": 1, "id": id, "version": "1.0.0", "abi": 2, "contributes": contributes,
    });
    let manifest = ModuleManifest::parse(json.to_string().as_bytes()).unwrap();
    (manifest, ())
}

fn accepted(resolution: &Resolution<()>) -> Vec<&str> {
    let accepted = resolution.accepted.iter();
    accepted
        .map(|(manifest, ())| manifest.id.as_str())
        .collect()
}

fn rejected(resolution: &Resolution<()>) -> Vec<(&str, String)> {
    let rejected = resolution.rejected.iter();
    rejected
        .map(|module| (module.manifest.id.as_str(), module.reason.to_string()))
        .collect()
}

#[test]
fn resolve____provider_given_last____comes_first() {
    let modules = vec![
        module("c", &[("b", "^1")]),
        module("x", &[]),
        module("b", &[("a", "^1")]),
        module("a", &[]),
    ];

    let resolution = resolve(modules);

    assert_eq!(accepted(&resolution), ["a", "b", "c", "x"]);
    assert_eq!(resolution.rejected, []);
}

#[test]
fn resolve____same_module_id____first_one_wins() {
    let resolution = resolve(vec![module("a", &[]), module("a", &[])]);

    assert_eq!(accepted(&resolution), ["a"]);
    let reason = "the module ID a already belongs to the module a";
    assert_eq!(rejected(&resolution), [("a", reason.to_owned())]);
}

#[test]
fn resolve____ids_differ_only_in_case____are_duplicates() {
    let resolution = resolve(vec![module("a", &[]), module("A", &[])]);

    assert_eq!(accepted(&resolution), ["a"]);
}

#[test]
fn resolve____same_panel_id____first_one_wins() {
    let modules = vec![with_panel("a", "main"), with_panel("b", "main")];

    let resolution = resolve(modules);

    assert_eq!(accepted(&resolution), ["a"]);
    let reason = "the panel main already belongs to the module a";
    assert_eq!(rejected(&resolution), [("b", reason.to_owned())]);
}

#[test]
fn resolve____page_with_the_id_of_a_panel____first_one_wins() {
    let modules = vec![
        with_page("a", "main"),
        with_panel("b", "main"),
        with_page("c", "Main"),
    ];

    let resolution = resolve(modules);

    assert_eq!(accepted(&resolution), ["a"]);
    let rejected = rejected(&resolution);
    assert_eq!(
        rejected[0].1,
        "the panel main already belongs to the module a"
    );
    assert_eq!(rejected[1].0, "c");
}

#[test]
fn resolve____missing_service____rejects_all_that_depend_on_it() {
    let modules = vec![
        module("c", &[("b", "^1")]),
        module("b", &[("none", "^1")]),
        module("a", &[]),
    ];

    let resolution = resolve(modules);

    let reason = |service| {
        format!(
            "it needs the service {service}, which neither this shell nor a usable module provides"
        )
    };
    assert_eq!(accepted(&resolution), ["a"]);
    assert_eq!(
        rejected(&resolution),
        [("b", reason("none")), ("c", reason("b"))]
    );
}

#[rstest]
#[case::fits("^1.2", None)]
#[case::newer_shell_needed(
    "^1.3",
    Some("it needs the service shell.a in version ^1.3, but the shell has 1.2.0")
)]
fn resolve____service_of_the_shell____counts_like_any_other(
    #[case] version: &str,
    #[case] expected: Option<&str>,
) {
    let shell = [Provided::new("shell.a", Version::new(1, 2, 0))];
    let modules = vec![
        module("a", &[("shell.a", version)]),
        module("b", &[("a", "^1")]),
    ];

    let resolution = super::resolve(modules, &shell);

    let rejected = rejected(&resolution);
    if let Some(expected) = expected {
        assert_eq!(rejected[0], ("a", expected.to_owned()));
        assert_eq!(rejected[1].0, "b");
    } else {
        assert_eq!(accepted(&resolution), ["a", "b"]);
        assert_eq!(rejected, []);
    }
}

#[test]
fn resolve____other_version____names_both_versions() {
    let resolution = resolve(vec![module("a", &[]), module("b", &[("a", "^2")])]);

    let reason = "it needs the service a in version ^2, but a has 1.2.0";
    assert_eq!(rejected(&resolution), [("b", reason.to_owned())]);
}

#[test]
fn resolve____cycle____rejects_its_members_and_their_users() {
    let modules = vec![
        module("a", &[("b", "^1")]),
        module("b", &[("c", "^1")]),
        module("c", &[("a", "^1")]),
        module("user", &[("a", "^1")]),
        module("other", &[]),
    ];

    let resolution = resolve(modules);

    let reasons = rejected(&resolution);
    assert_eq!(accepted(&resolution), ["other"]);
    assert_eq!(reasons.len(), 4);
    let reason = "it depends on itself: a needs b needs c needs a";
    assert_eq!(reasons[0], ("a", reason.to_owned()));
    assert_eq!(reasons[3].0, "user");
    assert!(reasons[3].1.contains("nor a usable module"));
}

#[test]
fn resolve____module_needs_itself____is_rejected() {
    let resolution = resolve(vec![module("a", &[("a", "^1")])]);

    let reason = "it depends on itself: a needs a";
    assert_eq!(rejected(&resolution), [("a", reason.to_owned())]);
}

proptest! {
    #[test]
    fn resolve____any_dependencies____each_provider_is_accepted_and_earlier(
        needs in vec(vec(0..8_usize, 0..3), 0..8),
    ) {
        let modules = needs.iter().enumerate().map(|(index, needs)| {
            let mut needs: Vec<String> = needs.iter().map(|need| format!("m{need}")).collect();
            needs.sort();
            needs.dedup();
            let needs: Vec<_> = needs.iter().map(|need| (need.as_str(), "^1")).collect();
            module(&format!("m{index}"), &needs)
        });

        let resolution = resolve(modules.collect());

        prop_assert_eq!(resolution.accepted.len() + resolution.rejected.len(), needs.len());
        let mut seen = HashSet::new();
        for (manifest, ()) in &resolution.accepted {
            for required in &manifest.requires {
                prop_assert!(seen.contains(&required.service));
            }
            seen.insert(manifest.id.clone());
        }
    }
}

#[test]
fn resolve____page_with_properties_of_another_module____is_rejected() {
    let page = json!({ "properties": [{ "id": "a.page", "kind": "note", "title": "Page" }] });
    let modules = vec![with_page("a", "a.page"), with_contributions("b", page)];

    let resolution = resolve(modules);

    assert_eq!(accepted(&resolution), ["a"]);
    let (module, reason) = &rejected(&resolution)[0];
    assert_eq!(*module, "b");
    assert!(reason.contains("a.page"), "{reason}");
}
