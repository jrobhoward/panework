#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;
use tempfile::TempDir;

use super::*;

const PLAIN: Format = Format {
    has_crlf: false,
    has_mark: false,
};
const CRLF: Format = Format {
    has_crlf: true,
    has_mark: false,
};
const MARKED: Format = Format {
    has_crlf: false,
    has_mark: true,
};

#[rstest]
#[case::as_on_linux("a\nb\n", "a\nb\n", PLAIN)]
#[case::as_on_windows("a\r\nb\r\n", "a\nb\n", CRLF)]
#[case::mixed("a\r\nb\n", "a\r\nb\n", PLAIN)]
#[case::no_end("a", "a", PLAIN)]
#[case::empty("", "", PLAIN)]
#[case::with_a_mark("\u{feff}a\n", "a\n", MARKED)]
fn read____each_kind_of_file____is_written_as_it_was(
    #[case] contents: &str,
    #[case] text: &str,
    #[case] format: Format,
) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a.txt");
    fs::write(&path, contents).unwrap();

    let loaded = read(&path).unwrap();
    let stamp = write(&path, &loaded.text, loaded.format).unwrap();

    assert_eq!((loaded.text.as_str(), loaded.format), (text, format));
    assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    assert_eq!(Stamp::of(&path), Some(stamp));
    // Nothing else is left in the directory.
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn read____not_a_text____is_refused() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a");
    fs::write(&path, b"a\0b").unwrap();
    assert_eq!(read(&path), Err("it is not a text in UTF-8".to_owned()));
    fs::write(&path, [0xff, 0xfe, 0x41]).unwrap();
    assert!(read(&path).is_err());

    assert_eq!(read(dir.path()), Err("it is not a file".to_owned()));
    assert!(read(&dir.path().join("missing")).is_err());
}

#[test]
fn read____too_large____is_refused() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a");
    // Takes no room on most disks.
    File::create(&path).unwrap().set_len(MAX_SIZE + 1).unwrap();

    assert_eq!(read(&path), Err("it is larger than 64 MiB".to_owned()));
}

#[test]
fn write____directory_is_missing____leaves_nothing() {
    let dir = TempDir::new().unwrap();

    assert!(write(&dir.path().join("b/a.txt"), "a", PLAIN).is_err());

    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn write____file_changes____has_another_stamp() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a.txt");
    assert_eq!(Stamp::of(&path), None);
    let stamp = write(&path, "a", PLAIN).unwrap();

    fs::write(&path, "ab").unwrap();

    assert_ne!(Stamp::of(&path), Some(stamp));
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn write____program____can_still_be_run() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("a.sh");
        fs::write(&path, "a").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();

        write(&path, "b", PLAIN).unwrap();

        assert_eq!(mode(&path), 0o750);
    }

    #[test]
    fn write____new_file____has_the_usual_permissions() {
        let dir = TempDir::new().unwrap();
        let (usual, own) = (dir.path().join("usual"), dir.path().join("own"));
        fs::write(&usual, "a").unwrap();

        write(&own, "a", PLAIN).unwrap();

        assert_eq!(mode(&own), mode(&usual));
    }

    #[test]
    fn write____link____stays_a_link() {
        let dir = TempDir::new().unwrap();
        let (file, link) = (dir.path().join("file"), dir.path().join("link"));
        fs::write(&file, "a").unwrap();
        symlink(&file, &link).unwrap();

        write(&link, "b", PLAIN).unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&file).unwrap(), "b");
    }
}

proptest! {
    #[test]
    fn decode____any_text____is_encoded_as_it_was(contents in "[\u{feff}a\r\n]{0,12}") {
        let (text, format) = decode(&contents);

        prop_assert_eq!(encode(&text, format), contents);
    }
}
