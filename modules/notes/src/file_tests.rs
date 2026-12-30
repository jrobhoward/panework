#![allow(non_snake_case)]

use tempfile::TempDir;

use super::*;

fn read(contents: &[u8]) -> Result<String, String> {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("file");
    fs::write(&path, contents).unwrap();
    read_text(&path)
}

#[test]
fn read_text____text____has_plain_line_breaks() {
    assert_eq!(read("é\r\nb\n".as_bytes()).unwrap(), "é\nb\n");
}

#[test]
fn read_text____not_text____is_an_error() {
    assert!(read(&[0xff, 0xfe]).unwrap_err().contains("not a text"));
    assert!(read(b"a\0b").unwrap_err().contains("not a text"));
}

#[test]
fn read_text____size_at_the_limit____is_the_largest_allowed() {
    let largest = vec![b'a'; 1024 * 1024];
    let too_large = vec![b'a'; 1024 * 1024 + 1];

    assert!(read(&largest).is_ok());
    assert!(read(&too_large).unwrap_err().contains("larger"));
}

#[test]
fn read_text____directory_or_missing____is_an_error() {
    let dir = TempDir::new().unwrap();

    assert!(read_text(dir.path()).unwrap_err().contains("not a file"));
    assert!(read_text(&dir.path().join("missing")).is_err());
}
