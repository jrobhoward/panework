#![allow(non_snake_case)]

use proptest::prelude::*;

use super::*;

fn recent(names: &[&str]) -> RecentFiles {
    let mut files = RecentFiles::default();
    for name in names {
        files.add(Path::new(name));
    }
    files
}

#[test]
fn add____file_that_is_there____comes_first_once() {
    let files = recent(&["a", "b", "a"]);

    assert!(files.paths().eq([Path::new("a"), Path::new("b")]));
}

#[test]
fn add____too_many____forgets_the_oldest() {
    let names: Vec<String> = (0..12).map(|number| number.to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();

    let files = recent(&names);

    assert_eq!(files.paths().count(), 10);
    assert_eq!(files.paths().next(), Some(Path::new("11")));
    assert_eq!(files.paths().last(), Some(Path::new("2")));
}

#[test]
fn encode____some_files____can_be_read_again() {
    let files = recent(&["/a b/é.txt", "/c"]);

    let json = files.encode().unwrap();

    assert_eq!(RecentFiles::decode(&json), Ok(files));
}

#[test]
fn decode____later_version____is_refused() {
    let error = RecentFiles::decode(br#"{ "version": 2, "recent": [] }"#).unwrap_err();

    assert!(error.contains("version 2"), "{error}");
}

#[cfg(unix)]
#[test]
fn short____each_path____is_recognized_in_the_menu() {
    let home = Some(Path::new("/home/a"));
    let long = format!("/home/a/{}/c/d.txt", "b".repeat(60));
    let name = format!("/{}", "é".repeat(70));

    assert_eq!(short(Path::new("/home/a/b.txt"), home), "~/b.txt");
    assert_eq!(short(Path::new("/home/ab/c.txt"), home), "/home/ab/c.txt");
    assert_eq!(short(Path::new("/home/a/b.txt"), None), "/home/a/b.txt");
    assert_eq!(short(Path::new(&long), home), "…/c/d.txt");
    assert_eq!(short(Path::new(&name), home), format!("…{name}"));
}

proptest! {
    #[test]
    fn decode____any_bytes____does_not_panic(json: Vec<u8>) {
        let _ = RecentFiles::decode(&json);
    }
}
