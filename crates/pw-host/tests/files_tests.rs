//! Files that modules open. The module is `crashy`, which says which file it was.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::env::temp_dir;
use std::path::Path;

use egui::Context;
use pw_host::{Catalogue, HostError, StateDir, Trust};
use pw_testing::{ModuleLibrary, ModulesDir};
use rstest::rstest;
use tempfile::TempDir;

/// Modules with these IDs, each of which opens files with these extensions.
struct Fixture {
    catalogue: Catalogue,
    _state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    fn new(modules: &[(&str, &str)]) -> Self {
        let library = ModuleLibrary::build("crashy");
        let mut dir = ModulesDir::new();
        for (id, extensions) in modules {
            let manifest = format!(
                r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 2,
                "contributes": {{ "files": [{{ "title": "T", "extensions": [{extensions}] }}] }} }}"#
            );
            dir = dir.with_bundle(id, &manifest, library.path());
        }
        let state = TempDir::new().unwrap();
        let saved = Some(StateDir::new(state.path()));
        Self {
            catalogue: Catalogue::scan(&Context::default(), dir.path(), Trust::Anyone, saved),
            _state: state,
            _modules: dir,
        }
    }

    fn open(&self, name: &str) -> Result<(), HostError> {
        self.catalogue.open_file(&temp_dir().join(name))
    }
}

#[rstest]
#[case::only_one_names_it("a.rs", "b")]
#[case::two_name_it("a.md", "b")]
#[case::none_names_it("a", "a")]
fn open_file____several_modules____best_one_gets_it(#[case] name: &str, #[case] expected: &str) {
    let fixture = Fixture::new(&[("a", r#""*""#), ("b", r#""rs", "md""#), ("c", r#""md""#)]);

    fixture.open(name).unwrap();

    let loaded = ["a", "b", "c"].map(|id| fixture.catalogue.is_loaded(id));
    assert_eq!(loaded, ["a", "b", "c"].map(|id| id == expected));
}

#[test]
fn open_file____no_module_for_it____says_so() {
    let fixture = Fixture::new(&[("a", r#""txt""#)]);

    assert_eq!(fixture.open("a.rs"), Err(HostError::NoModuleForFile));
    // A path without a name.
    let root = fixture.catalogue.open_file(Path::new("/"));
    assert_eq!(root, Err(HostError::NoModuleForFile));
}

#[test]
fn open_file____refused____has_the_reason_and_is_no_problem() {
    let fixture = Fixture::new(&[("a", r#""txt""#)]);

    let error = fixture.open("refused.txt").unwrap_err();

    assert_eq!(error.to_string(), "refused on purpose");
    assert!(fixture.catalogue.problems().is_empty());
}

#[test]
fn open_file____module_panics____is_a_problem() {
    let fixture = Fixture::new(&[("a", r#""txt""#)]);

    assert!(fixture.open("panic.txt").is_err());

    assert_eq!(fixture.catalogue.problems()[0].source, "a");
}

#[cfg(unix)]
#[test]
fn open_file____path_is_not_unicode____is_refused() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let fixture = Fixture::new(&[("a", r#""txt""#)]);

    let path = temp_dir().join(OsStr::from_bytes(b"\xff.txt"));
    let error = fixture.catalogue.open_file(&path).unwrap_err();

    assert_eq!(error.to_string(), "its path is not Unicode");
    assert!(!fixture.catalogue.is_loaded("a"));
}
