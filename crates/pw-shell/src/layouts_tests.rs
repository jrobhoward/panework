#![allow(non_snake_case)]

use super::*;

/// With these panels as tabs.
fn layout(panels: &[&str]) -> Layout {
    let panels = serde_json::to_string(panels).unwrap();
    let json = format!(
        r#"{{"version":1,"main":{{"tabs":{{"panels":{panels},"active":0}}}},"windows":[],"known":[]}}"#
    );
    Layout::decode(json.as_bytes()).unwrap()
}

fn sample() -> Layouts {
    let mut layouts = Layouts::default();
    layouts.save("Night", layout(&["a", "b"]));
    layouts.save("Day", layout(&["b", "c"]));
    layouts
}

#[test]
fn decode____saved____is_the_same() {
    let mut layouts = sample();
    layouts.set_start(Some("Night".to_owned()));

    let decoded = Layouts::decode(&layouts.encode().unwrap()).unwrap();

    assert_eq!(decoded, layouts);
}

#[test]
fn decode____unusable____is_an_error() {
    let inner = br#"{"version":1,"start":null,"last":null,"layouts":[{"name":"a",
        "layout":{"version":9,"main":null,"windows":[],"known":[]}}]}"#;
    let outer = br#"{"version":9,"start":null,"last":null,"layouts":[]}"#;

    for json in [&b"junk"[..], inner, outer] {
        assert!(Layouts::decode(json).is_err());
    }
}

#[test]
fn save____name_is_used____replaces_it_in_its_place() {
    let mut layouts = sample();

    let old = layouts.save("Night", layout(&["x"]));

    assert_eq!(old, Some(layout(&["a", "b"])));
    assert_eq!(layouts.names().collect::<Vec<_>>(), ["Night", "Day"]);
    assert_eq!(layouts.last(), Some("Night"));
    assert!(layouts.contain("x") && !layouts.contain("a"));
}

#[test]
fn delete____is_used_at_the_start____is_not_any_more() {
    let mut layouts = sample();
    layouts.set_start(Some("Day".to_owned()));

    let old = layouts.delete("Day");

    assert_eq!(old, Some(layout(&["b", "c"])));
    assert_eq!((layouts.start(), layouts.last()), (None, None));
    layouts.save("Day", layout(&["a"]));
    assert_eq!(layouts.start(), None);
}

#[test]
fn start____name_does_not_exist____is_none() {
    let mut layouts = sample();

    layouts.set_start(Some("Week".to_owned()));

    assert_eq!(layouts.start(), None);
}

#[test]
fn forget____panel_in_several____is_in_none() {
    let mut layouts = sample();

    layouts.forget("b");

    assert!(!layouts.contain("b"));
    assert_eq!(layouts.get("Night").unwrap().panels(), ["a"]);
}
