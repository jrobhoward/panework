#![allow(non_snake_case)]

use std::collections::BTreeSet;

use rstest::rstest;

use super::*;

#[rstest]
#[case("src/main.rs", Some("Rust"))]
#[case("Cargo.toml", Some("TOML"))]
#[case("Cargo.lock", Some("TOML"))]
#[case("README.MD", Some("Markdown"))]
#[case("Makefile", Some("Make and CMake"))]
#[case(".bashrc", Some("Shell"))]
#[case("notes.txt", None)]
#[case("", None)]
fn of____each_name____has_its_language(#[case] path: &str, #[case] expected: Option<&str>) {
    let language = Language::of(Path::new(path));

    assert_eq!(language.map(|language| language.name), expected);
}

#[test]
fn languages____all____have_kinds_of_files_of_their_own() {
    let mut seen = BTreeSet::new();

    for language in &LANGUAGES {
        for file in language.files {
            assert!(seen.insert(file), "{file} is in two languages");
            assert_eq!(*file, file.to_lowercase());
        }
        // The number of the quotes is in the state.
        assert!(language.quotes.len() < 256);
        if language.ignores_case {
            let mut words = language.keywords.iter();
            assert!(words.all(|word| *word == word.to_lowercase()));
        }
    }
}
