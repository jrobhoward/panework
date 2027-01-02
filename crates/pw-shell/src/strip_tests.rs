#![allow(non_snake_case)]

use proptest::prelude::*;

use super::*;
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
    strip.push(window(&["a", "b"]));
    strip.push(window(&["c"]));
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

    strip.retain(&mut |id| id != "c" && id != "a");

    assert_eq!(strip, Strip(vec![window(&["b"])]));
}

#[test]
fn restore____window____is_where_it_was() {
    let Restored {
        mut dock,
        mut positions,
        ..
    } = Restored::default();

    let without_place = window(&["a", "b"]).restore(&mut dock, &mut positions);

    assert!(without_place.is_empty());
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

/// Any arrangement of tabs. The panels are numbered later, so that each has its own ID.
fn area() -> impl Strategy<Value = Area> {
    let tabs = (1..3_usize, 0..2_usize).prop_map(|(panels, active)| Area::Tabs {
        panels: vec![String::new(); panels],
        active: active.min(panels - 1),
    });
    tabs.prop_recursive(5, 12, 2, |area| {
        (any::<bool>(), 0.1..0.9_f32, area.clone(), area).prop_map(
            |(columns, fraction, first, second)| Area::Split {
                columns,
                fraction,
                parts: Box::new((first, second)),
            },
        )
    })
}

fn number(area: &mut Area, next: &mut usize) {
    match area {
        Area::Tabs { panels, .. } => {
            for id in panels {
                *id = next.to_string();
                *next += 1;
            }
        }
        Area::Split { parts, .. } => {
            number(&mut parts.0, next);
            number(&mut parts.1, next);
        }
    }
}

/// Minimizes the tabs that a panel is among, unless they are already.
fn minimize(strip: &mut Strip, dock: &mut DockState<String>, panel_id: &str) {
    if let Some(tab) = dock.find_tab_from(|id| id == panel_id) {
        assert!(strip.minimize(dock, tab.node_path(), MarginF32::ZERO));
    }
}

proptest! {
    #[test]
    fn minimize____docked_in_any_order____all_come_back_to_where_they_were(
        mut area in area(),
        out in Just((0..30_usize).collect::<Vec<_>>()).prop_shuffle(),
        back in Just((0..30_usize).collect::<Vec<_>>()).prop_shuffle(),
        stay in 0..4_usize,
    ) {
        number(&mut area, &mut 0);
        let Restored { mut dock, mut positions, mut strip, .. } = Restored::default();
        area.replace(dock.main_surface_mut());

        for id in out.iter().skip(stay) {
            minimize(&mut strip, &mut dock, &id.to_string());
        }
        // Not only in the order in which they were minimized.
        for id in &back {
            if let Some(minimized) = strip.take(&id.to_string()) {
                let without_place = minimized.restore(&mut dock, &mut positions);
                prop_assert!(without_place.is_empty());
            }
        }

        // Which tab is in front is up to the one who brings them back.
        prop_assert_eq!(Area::of(dock.main_surface()), Some(area));
    }
}
