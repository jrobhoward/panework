#![allow(non_snake_case)]

use tempfile::TempDir;

use super::*;

#[test]
fn read____after_write____returns_the_contents() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path().join("a/b"));
    assert_eq!(state.read("x").unwrap(), None);

    state.write("x", b"one").unwrap();
    state.write("x", b"two").unwrap();

    assert_eq!(state.read("x").unwrap(), Some(b"two".to_vec()));
    assert_eq!(fs::read_dir(dir.path().join("a/b")).unwrap().count(), 1);
}

#[test]
fn set_aside____file____keeps_it_under_another_name() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());
    state.write("x", b"one").unwrap();

    let path = state.set_aside("x").unwrap();

    assert_eq!(state.read("x").unwrap(), None);
    assert_eq!(fs::read(path).unwrap(), b"one");
}
