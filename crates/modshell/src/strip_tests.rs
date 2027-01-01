#![allow(non_snake_case)]

use super::*;
use crate::area::Area;
use crate::layout::Restored;

fn window(panels: &[&str]) -> Minimized {
    Minimized::Window(Window {
        position: [20.0, 30.0],
        size: [300.0, 200.0],
        area: Area::Tabs {
            panels: panels.iter().map(|id| (*id).to_owned()).collect(),
            active: 0,
        },
    })
}

fn strip() -> Strip {
    let mut strip = Strip::default();
    strip.add(window(&["a", "b"]));
    strip.add(window(&["c"]));
    strip
}

#[test]
fn take____one_of_two____takes_both() {
    let mut strip = strip();

    let taken = strip.take("b");

    assert_eq!(taken, Some(window(&["a", "b"])));
    assert_eq!(strip.panels().collect::<Vec<_>>(), ["c"]);
    assert_eq!(strip.take("b"), None);
}

#[test]
fn retain____last_one_of_its_window____leaves_nothing_of_it() {
    let mut strip = strip();

    strip.retain(|id| id != "c" && id != "a");

    assert_eq!(strip, Strip(vec![window(&["b"])]));
}

#[test]
fn restore____window____is_where_it_was() {
    let Restored {
        mut dock,
        mut positions,
        ..
    } = Restored::default();

    window(&["a", "b"]).restore(&mut dock, &mut positions);

    let open: Vec<_> = dock.iter_all_tabs().map(|(_, id)| id.as_str()).collect();
    assert_eq!(open, ["a", "b"]);
    assert_eq!(dock.main_surface().num_tabs(), 0);
}

#[test]
fn shorten____long_title____is_cut_off() {
    let long = "Ä".repeat(TITLE_LENGTH);
    assert_eq!(shorten(&long), long);

    let short = shorten(&format!("{long}x"));

    assert_eq!(short.chars().count(), TITLE_LENGTH);
    assert!(short.ends_with('…'));
}
