#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "helper functions of tests are not covered by clippy.toml"
)]

use std::fs;

use egui::Context;
use minisign::{KeyAlgorithm, KeyPair};
use proptest::prelude::*;
use pw_host::{Catalogue, Choices, HostError, Trust, Usage};
use pw_testing::{ModulesDir, bundle_builder};
use rustbridge_bundle::SigningKey;

const PANEL: &str = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 1,
    "contributes": { "panels": [{ "id": "a.main", "title": "A" }],
                     "commands": [{ "id": "a.run", "title": "Run" }] } }"#;

fn scan(dir: &ModulesDir) -> Catalogue {
    Catalogue::scan(&Context::default(), dir.path(), Trust::Anyone, None)
}

fn ids(catalogue: &Catalogue) -> Vec<&str> {
    catalogue.manifests().map(|m| m.id.as_str()).collect()
}

fn problems(catalogue: &Catalogue) -> Vec<String> {
    catalogue
        .problems()
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn key() -> SigningKey {
    let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let secret = pair.sk.to_box(None).unwrap().to_string();
    SigningKey::from_minisign(&secret, None, pair.pk.to_base64()).unwrap()
}

/// A directory with the bundle `a`, signed or not.
fn dir_signed_with(key: Option<SigningKey>) -> ModulesDir {
    let dir = ModulesDir::new();
    let library = dir.path().join("library");
    fs::write(&library, "not a library").unwrap();
    let mut builder = bundle_builder("a", PANEL, &library);
    if let Some(key) = key {
        builder = builder.with_signing_key(key);
    }
    builder.write(dir.bundle("a")).unwrap();
    dir
}

#[test]
fn scan____library_is_broken____is_not_noticed_until_first_use() {
    let dir = ModulesDir::new().with_broken_library("a", PANEL);
    let catalogue = scan(&dir);
    assert_eq!(ids(&catalogue), ["a"]);
    assert_eq!(problems(&catalogue), Vec::<String>::new());

    let first = catalogue.create_panel("a.main").unwrap_err();
    let second = catalogue.run_command("a.run").unwrap_err();

    assert!(matches!(first, HostError::Load { .. }));
    assert_eq!(first, second);
    assert_eq!(catalogue.problems().len(), 1);
    assert!(!catalogue.is_loaded("a"));
}

#[test]
fn scan_chosen____module_off____has_nothing_of_it_and_is_no_problem() {
    let dir = ModulesDir::new()
        .with_module("crashy")
        .with_module("notes")
        .with_module("search");
    let mut choices = Choices::default();
    choices.off.insert("pw.notes".to_owned());

    let (ctx, trust) = (Context::default(), Trust::Anyone);
    let catalogue = Catalogue::scan_chosen(&ctx, dir.path(), trust, None, &choices);

    // `search` needs a service of `notes`.
    assert_eq!(ids(&catalogue), ["pw.crashy"]);
    assert_eq!(problems(&catalogue), Vec::<String>::new());
    assert!(catalogue.create_panel("notes.main").is_err());
    let usages: Vec<&Usage> = catalogue.found().map(|(_, usage)| usage).collect();
    let module = "pw.notes".to_owned();
    assert_eq!(
        usages,
        [&Usage::Used, &Usage::Off, &Usage::Waits { module }]
    );
    let all = catalogue.usages_with(&Choices::default());
    assert_eq!(all, [const { Usage::Used }; 3]);
    for (panel_id, is_unused) in [
        ("notes.main", true),
        ("notes.note#3", true),
        ("search.results", true),
        ("crashy.main", false),
        ("nobody.main", false),
    ] {
        let info = catalogue.unused_panel_info(panel_id);
        assert_eq!(info.is_some(), is_unused, "{panel_id}");
    }
}

#[test]
fn has_failed____library_is_broken____only_after_the_first_use() {
    let dir = ModulesDir::new().with_broken_library("a", PANEL);
    let catalogue = scan(&dir);
    assert!(!catalogue.has_failed("a"));

    let _ = catalogue.create_panel("a.main");

    assert!(catalogue.has_failed("a"));
}

#[test]
fn create_panel____two_modules____loads_only_the_one_that_is_used() {
    let dir = ModulesDir::new().with_module("notes").with_module("crashy");
    let catalogue = scan(&dir);
    assert_eq!(ids(&catalogue), ["pw.crashy", "pw.notes"]);
    assert!(!catalogue.is_loaded("pw.notes"));

    let panel = catalogue.create_panel("crashy.main").unwrap();

    assert_eq!(panel.error(), None);
    assert!(catalogue.is_loaded("pw.crashy"));
    assert!(!catalogue.is_loaded("pw.notes"));
    assert_eq!(problems(&catalogue), Vec::<String>::new());
}

#[test]
fn run_command____not_loaded____loads_the_module() {
    let dir = ModulesDir::new().with_module("notes");
    let catalogue = scan(&dir);

    catalogue.run_command("notes.new").unwrap();

    assert!(catalogue.is_loaded("pw.notes"));
}

#[test]
fn start_next____modules_that_want_it____are_loaded_one_by_one() {
    let start = |id: &str| {
        format!(
            r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1, "start": true }}"#
        )
    };
    let dir = ModulesDir::new()
        .with_broken_library("a", &start("a"))
        .with_module_as("b", "crashy", &start("b"))
        .with_module("notes");
    let catalogue = scan(&dir);
    assert!(catalogue.has_module_to_start());

    let broken = catalogue.start_next();
    let after_broken = catalogue.is_loaded("b");
    let good = catalogue.start_next();
    let none = catalogue.start_next();

    assert!(broken && good && !none);
    assert!(!after_broken);
    assert!(catalogue.is_loaded("b"));
    assert!(!catalogue.is_loaded("pw.notes"));
    assert!(!catalogue.has_module_to_start());
    assert_eq!(catalogue.problems().len(), 1, "{:?}", problems(&catalogue));
}

#[test]
fn use____unknown_id____is_an_error() {
    let catalogue = scan(&ModulesDir::new());

    let panel = catalogue.create_panel("x").unwrap_err();
    let command = catalogue.run_command("x").unwrap_err();

    assert_eq!(panel, HostError::UnknownPanel("x".to_owned()));
    assert_eq!(command, HostError::UnknownCommand("x".to_owned()));
}

#[test]
fn scan____bad_bundles____are_reported_and_skipped() {
    let other_abi = PANEL.replace(r#""abi": 1"#, r#""abi": 99"#);
    let dir = ModulesDir::new()
        .with_broken_library("a", PANEL)
        .with_broken_library("b-copy", PANEL)
        .with_broken_library("c-abi", &other_abi)
        .with_broken_library("d-syntax", "{");
    fs::write(dir.bundle("e-junk"), "junk").unwrap();
    fs::create_dir(dir.bundle("f-directory")).unwrap();
    fs::write(dir.path().join("readme.txt"), "ignored").unwrap();

    let catalogue = scan(&dir);

    let problems = problems(&catalogue);
    assert_eq!(ids(&catalogue), ["a"]);
    assert_eq!(problems.len(), 5, "{problems:?}");
    let expected = [
        ("b-copy.rbp: ", "already belongs"),
        ("c-abi.rbp: ", "version 99"),
        ("d-syntax.rbp: ", "can't be read"),
        ("e-junk.rbp: ", ""),
        ("f-directory.rbp: ", "not a readable file"),
    ];
    for (file, message) in expected {
        let found = |problem: &&String| problem.starts_with(file) && problem.contains(message);
        assert!(problems.iter().any(|p| found(&p)), "{file} {problems:?}");
    }
}

#[test]
fn scan____no_directory____is_reported() {
    let dir = ModulesDir::new();

    let missing = dir.path().join("none");
    let catalogue = Catalogue::scan(&Context::default(), &missing, Trust::Anyone, None);

    assert_eq!(catalogue.problems().len(), 1);
}

#[test]
fn scan____module_json_changed____is_rejected() {
    let dir = ModulesDir::new().with_broken_library("a", PANEL);
    let changed = PANEL.replace("a.main", "b.main");
    let library = dir.path().join("not-a-library");
    // Takes the bundle's manifest, with the old checksum, and puts another module.json beside it.
    let mut old = bundle_builder("a", PANEL, &library);
    let schemas = old.manifest_mut().schemas.clone();
    let mut new = bundle_builder("a", &changed, &library);
    new.manifest_mut().schemas = schemas;
    new.write(dir.bundle("a")).unwrap();

    let catalogue = scan(&dir);

    assert_eq!(
        problems(&catalogue),
        ["a.rbp: the checksum of module.json is wrong"]
    );
}

#[test]
fn scan____trusted_key____accepts_only_its_signatures() {
    let trusted = key();
    let trust = Trust::from_key_file(&format!(
        "untrusted comment: minisign public key\n{}\n",
        trusted.public_key_base64()
    ))
    .unwrap();
    let scan = |dir: &ModulesDir| {
        let catalogue = Catalogue::scan(&Context::default(), dir.path(), trust.clone(), None);
        (ids(&catalogue).len(), problems(&catalogue))
    };

    let (accepted, _) = scan(&dir_signed_with(Some(trusted)));
    let (other_key, _) = scan(&dir_signed_with(Some(key())));
    let unsigned = scan(&dir_signed_with(None));

    assert_eq!((accepted, other_key), (1, 0));
    assert_eq!(unsigned, (0, vec!["a.rbp: it is not signed".to_owned()]));
}

#[test]
fn create_panel____bundle_replaced_after_scan____checks_the_signature_again() {
    let trusted = key();
    let trust = Trust::Key(trusted.public_key_base64().to_owned());
    let dir = dir_signed_with(Some(trusted));
    let catalogue = Catalogue::scan(&Context::default(), dir.path(), trust, None);
    let unsigned = dir_signed_with(None);
    fs::copy(unsigned.bundle("a"), dir.bundle("a")).unwrap();

    let error = catalogue.create_panel("a.main").unwrap_err().to_string();

    assert!(
        error.contains("signature") || error.contains("minisig"),
        "{error}"
    );
}

#[test]
fn from_key_file____only_a_comment____is_none() {
    assert_eq!(Trust::from_key_file("untrusted comment: x\n\n"), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn scan____damaged_bundle____does_not_panic(at: prop::sample::Index, byte: u8) {
        let dir = ModulesDir::new().with_broken_library("a", PANEL);
        let mut bytes = fs::read(dir.bundle("a")).unwrap();
        let at = at.index(bytes.len());
        bytes[at] = byte;
        fs::write(dir.bundle("a"), bytes).unwrap();

        let catalogue = scan(&dir);

        let _ = catalogue.create_panel("a.main");
    }
}
