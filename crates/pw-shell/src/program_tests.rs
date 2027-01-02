#![allow(non_snake_case)]

use std::path::PathBuf;

use proptest::prelude::*;
use rstest::rstest;
use serde_json::json;
use tempfile::TempDir;

use super::*;

/// Writes the file, and an icon with these sides in pixels.
fn write(dir: &TempDir, json: &serde_json::Value, icon: [u32; 2]) -> PathBuf {
    let [width, height] = icon;
    let icon = IconData {
        rgba: vec![200; (width * height * 4) as usize],
        width,
        height,
    };
    let png = icon_data::IconDataExt::to_png_bytes(&icon).unwrap();
    fs::write(dir.path().join("icon.png"), png).unwrap();
    let path = dir.path().join(FILE);
    fs::write(&path, json.to_string()).unwrap();
    path
}

#[test]
fn read____all_fields____are_there() {
    let dir = TempDir::new().unwrap();
    let json = json!({
        "id": "historian", "name": "Historian", "version": "1.2", "about": "Shows values.\nAnd saves them.",
        "icon": "icon.png", "off": ["pw.notes"], "later": [1]
    });

    let program = Program::read(&write(&dir, &json, [4, 4])).unwrap();

    assert_eq!((&*program.id, &*program.name), ("historian", "Historian"));
    assert_eq!(program.version.as_deref(), Some("1.2"));
    assert!(program.about.unwrap().ends_with("saves them."));
    assert_eq!(program.off, ["pw.notes".to_owned()].into());
    let icon = program.icon.unwrap();
    assert_eq!((icon.width, icon.height, icon.rgba.len()), (4, 4, 64));
}

#[test]
fn read____example_in_the_repository____is_usable() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../programs/historian/program.json"
    );

    let program = Program::read(Path::new(path)).unwrap();

    assert_eq!(program.name, "Historian");
    assert!(program.icon.is_some());
    assert_eq!(program.off, Program::default().off);
}

#[test]
fn read____only_what_is_needed____has_no_icon() {
    let dir = TempDir::new().unwrap();
    let json = json!({ "id": "a", "name": "A" });

    let program = Program::read(&write(&dir, &json, [4, 4])).unwrap();

    assert!(program.icon.is_none() && program.version.is_none() && program.about.is_none());
}

#[rstest]
#[case::no_name(json!({ "id": "a" }), "name")]
#[case::blank_name(json!({ "id": "a", "name": " " }), "the name")]
#[case::line_break(json!({ "id": "a", "name": "A", "version": "1\n2" }), "the version")]
#[case::empty_id(json!({ "id": "", "name": "A" }), "the id")]
#[case::parent_directory(json!({ "id": "..", "name": "A" }), "the id")]
#[case::other_directory(json!({ "id": "a/b", "name": "A" }), "the id")]
#[case::long_text(json!({ "id": "a", "name": "A", "about": "a".repeat(10_001) }), "longer than")]
#[case::missing_icon(json!({ "id": "a", "name": "A", "icon": "none.png" }), "the icon")]
#[case::not_an_icon(json!({ "id": "a", "name": "A", "icon": "program.json" }), "the icon")]
fn read____mistake____says_what_is_wrong(#[case] json: serde_json::Value, #[case] expected: &str) {
    let dir = TempDir::new().unwrap();

    let error = Program::read(&write(&dir, &json, [4, 4])).err().unwrap();

    let error = format!("{error:#}");
    assert!(error.contains(expected), "{error}");
    // It says where the mistake is.
    assert!(error.contains(&*dir.path().to_string_lossy()), "{error}");
}

#[rstest]
#[case::not_square([4, 8])]
#[case::too_large([1028, 1028])]
fn read____icon_with_unusable_size____says_so(#[case] icon: [u32; 2]) {
    let dir = TempDir::new().unwrap();
    let json = json!({ "id": "a", "name": "A", "icon": "icon.png" });

    let error = Program::read(&write(&dir, &json, icon)).err().unwrap();

    assert!(format!("{error:#}").contains("a square"));
}

proptest! {
    #[test]
    fn read____arbitrary_bytes____does_not_panic(json: Vec<u8>, icon: Vec<u8>) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, json).unwrap();
        let _ = Program::read(&path);
        let path = dir.path().join("icon.png");
        fs::write(&path, icon).unwrap();
        let _ = read_icon(&path);
    }
}
