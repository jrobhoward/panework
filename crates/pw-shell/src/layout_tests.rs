#![allow(non_snake_case)]

use egui::{Context, Frame, Id, Pos2, RawInput, Rect, Ui, WidgetText, pos2, vec2};
use egui_dock::{DockArea, NodeIndex, TabViewer};
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::shell::dock_style;
use crate::strip::Minimized;

struct Viewer;

impl TabViewer for Viewer {
    type Tab = String;

    fn id(&mut self, tab: &mut String) -> Id {
        Id::unique(tab)
    }

    fn title(&mut self, tab: &mut String) -> WidgetText {
        tab.as_str().into()
    }

    fn ui(&mut self, _ui: &mut Ui, _tab: &mut String) {}
}

/// Draws a frame, which panics if the state is not consistent.
fn draw_with(ctx: &Context, dock: &mut DockState<String>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
        ..RawInput::default()
    };
    let output = ctx.run_ui(input, |ui| {
        let style = dock_style(ui);
        DockArea::new(dock)
            .style(style)
            .show_inside(ui, &mut Viewer);
    });
    output.drop_without_applying_deltas();
}

fn draw(dock: &mut DockState<String>) {
    let ctx = Context::default();
    for _ in 0..3 {
        draw_with(&ctx, dock);
    }
}

/// Builds and draws the state like the shell does.
fn restore(layout: Layout, exists: impl Fn(&str) -> bool) -> DockState<String> {
    let Restored {
        mut dock,
        positions,
        ..
    } = layout.restore(exists, |_| false);
    let ctx = Context::default();
    draw_with(&ctx, &mut dock);
    positions.apply(&mut dock);
    draw_with(&ctx, &mut dock);
    draw_with(&ctx, &mut dock);
    dock
}

fn tabs(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

fn sample() -> DockState<String> {
    let mut dock = DockState::new(tabs(&["a", "b"]));
    let main = dock.main_surface_mut();
    let [old, _] = main.split_below(NodeIndex::root(), 0.7, tabs(&["c"]));
    main.split_left(old, 0.2, tabs(&["d", "e"]));
    let window = dock.add_window(tabs(&["f"]));
    let state = dock.get_window_state_mut(window).unwrap();
    state.set_position(pos2(100.0, 120.0));
    state.set_size(vec2(300.0, 200.0));
    draw(&mut dock);
    dock
}

fn open(dock: &DockState<String>) -> Vec<&str> {
    dock.iter_all_tabs().map(|(_, id)| id.as_str()).collect()
}

fn frame() -> MarginF32 {
    Frame::window(&Context::default().global_style()).total_margin()
}

fn saved(dock: &DockState<String>) -> Layout {
    saved_with(dock, &Strip::default())
}

fn saved_with(dock: &DockState<String>, strip: &Strip) -> Layout {
    Layout::of(
        WindowSize::default(),
        dock,
        strip,
        Vec::new(),
        frame(),
        tabs(&["a"]),
        // `a` has the title from the manifest.
        ["b", "x"]
            .map(|id| (id.to_owned(), format!("Title of {id}")))
            .into(),
    )
}

#[test]
fn restore____saved_repeatedly____stays_the_same() {
    let first = saved(&sample());
    assert_eq!(first.windows[0].position, [100.0, 120.0]);
    assert_eq!(first.windows[0].size, [300.0, 200.0]);
    assert_eq!(open(&sample()).len(), 6);

    let mut layout = Layout::decode(&first.encode().unwrap()).unwrap();
    for _ in 0..3 {
        let dock = restore(layout, |_| true);
        layout = saved(&dock);
    }

    assert_eq!(layout, first);
}

#[test]
fn restore____window_near_the_corner____stays_there() {
    let mut first = saved(&sample());
    first.windows[0].position = [480.0, 380.0];

    let layout = Layout::decode(&first.encode().unwrap()).unwrap();
    let dock = restore(layout, |_| true);

    assert_eq!(saved(&dock).windows, first.windows);
}

#[test]
fn restore____panels_were_minimized____are_in_the_strip_with_their_titles() {
    let window = Window {
        position: [20.0, 30.0],
        size: [300.0, 200.0],
        area: Area::Tabs {
            panels: tabs(&["x", "y", "f"]),
            active: 1,
        },
    };
    let mut strip = Strip::default();
    strip.push(Minimized::Window(window));
    let layout = Layout::decode(&saved_with(&sample(), &strip).encode().unwrap()).unwrap();
    assert_eq!(layout.titles()["x"], "Title of x");

    let restored = layout.restore(|id| id != "x", |_| false);

    // One of them is gone, and another one is open.
    assert_eq!(restored.strip.panels().collect::<Vec<_>>(), ["y"]);
}

#[test]
fn restore____panels_are_gone____leaves_out_their_areas() {
    let saved = saved(&sample());

    let dock = restore(saved, |id| matches!(id, "b" | "c"));

    assert_eq!(open(&dock), ["b", "c"]);
}

/// Saves the layout while some panels are away, and builds it again when they are back.
fn away_and_back(layout: Layout, away: &[&str]) -> Restored {
    let is_away = |id: &str| away.contains(&id);
    let Restored {
        mut dock,
        positions,
        strip,
        away,
        ..
    } = layout.restore(|id| !is_away(id), is_away);
    let ctx = Context::default();
    draw_with(&ctx, &mut dock);
    positions.apply(&mut dock);
    draw_with(&ctx, &mut dock);
    draw_with(&ctx, &mut dock);
    assert!(open(&dock).iter().all(|id| !is_away(id)));
    let size = WindowSize::default();
    let (known, titles) = (Vec::new(), BTreeMap::new());
    let saved = Layout::of(size, &dock, &strip, away, frame(), known, titles);
    let saved = Layout::decode(&saved.encode().unwrap()).unwrap();
    saved.restore(|_| true, |_| false)
}

#[rstest]
#[case::tab_in_front(&["a"])]
#[case::tab_behind(&["b"])]
#[case::all_tabs_of_an_area(&["d", "e"])]
#[case::neighbours(&["a", "b", "c"])]
#[case::own_window(&["f"])]
#[case::all(&["a", "b", "c", "d", "e", "f"])]
fn restore____panels_were_away____are_where_they_were(#[case] away: &[&str]) {
    let first = saved(&sample());

    let back = away_and_back(first.clone(), away);

    assert!(back.away.is_empty() && back.without_place.is_empty());
    let Restored {
        mut dock,
        positions,
        ..
    } = back;
    let ctx = Context::default();
    draw_with(&ctx, &mut dock);
    positions.apply(&mut dock);
    draw_with(&ctx, &mut dock);
    draw_with(&ctx, &mut dock);
    let second = saved(&dock);
    assert_eq!(second.windows, first.windows);
    if away.len() < 3 {
        assert_eq!(second.main, first.main);
    }
    let sorted = |dock: &DockState<String>| {
        let mut ids: Vec<String> = open(dock).into_iter().map(str::to_owned).collect();
        ids.sort();
        ids
    };
    assert_eq!(sorted(&dock), sorted(&sample()));
}

#[test]
fn restore____minimized_panels_were_away____are_in_the_strip_again() {
    let window = Window {
        position: [20.0, 30.0],
        size: [300.0, 200.0],
        area: Area::Tabs {
            panels: tabs(&["x", "y"]),
            active: 1,
        },
    };
    let mut strip = Strip::default();
    strip.push(Minimized::Window(window));
    strip.push(Minimized::Docked {
        area: Area::Tabs {
            panels: tabs(&["z"]),
            active: 0,
        },
        neighbours: Vec::new(),
    });
    let layout = saved_with(&sample(), &strip);

    let one = away_and_back(layout.clone(), &["x"]);
    let all = away_and_back(layout, &["x", "y", "z"]);

    assert_eq!(one.strip, strip);
    assert_eq!(all.strip, strip);
}

#[test]
fn restore____panel_is_away____is_kept_until_its_module_is_gone() {
    let layout = saved(&sample());
    let restored = layout.restore(|id| id != "c", |id| id == "c");
    let size = WindowSize::default();
    let (known, titles) = (Vec::new(), BTreeMap::new());
    let (dock, strip) = (&restored.dock, &restored.strip);
    let saved = Layout::of(size, dock, strip, restored.away, frame(), known, titles);
    assert!(saved.panels().iter().any(|id| *id == "c"));

    let still_away = saved.clone().restore(|id| id != "c", |id| id == "c");
    let gone = saved.restore(|id| id != "c", |_| false);

    assert_eq!(still_away.away.len(), 1);
    assert!(gone.away.is_empty() && gone.without_place.is_empty());
}

#[test]
fn restore____all_panels_gone____is_empty() {
    let saved = saved(&sample());

    let dock = restore(saved, |_| false);

    assert!(open(&dock).is_empty());
}

#[test]
fn decode____from_an_older_shell____is_accepted() {
    let older = r#"{ "version": 1, "main": null, "windows": [], "known": ["a"] }"#;

    let layout = Layout::decode(older.as_bytes()).unwrap();

    assert!(layout.knows("a") && layout.titles().is_empty());
    assert_eq!(layout.main_window(), WindowSize::default());
    assert_eq!(layout.minimized, Strip::default());
    let saved = saved(&sample());
    assert_eq!(saved.titles()["b"], "Title of b");
    assert!(!saved.titles().contains_key("a"));
}

#[test]
fn decode____unusable____is_an_error() {
    let later = r#"{ "version": 2, "main": null, "windows": [], "known": [] }"#;
    for json in ["", "junk", "{}", later] {
        assert!(Layout::decode(json.as_bytes()).is_err(), "{json}");
    }
}

fn area() -> impl Strategy<Value = Area> {
    let id = prop::sample::select(vec!["a", "b", "c", "d", "e", "f", "g", "h"]);
    let ids = prop::collection::vec(id, 0..4);
    let tabs = (ids, 0..6_usize).prop_map(|(ids, active)| Area::Tabs {
        panels: tabs(&ids),
        active,
    });
    tabs.prop_recursive(14, 40, 2, |area| {
        (any::<bool>(), any::<f32>(), area.clone(), area).prop_map(
            |(columns, fraction, first, second)| Area::Split {
                columns,
                fraction,
                parts: Box::new((first, second)),
            },
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn restore____any_description____can_be_drawn(
        main in prop::option::of(area()),
        window in area(),
        minimized in area(),
        position: [f32; 2],
        size: [f32; 2],
    ) {
        let minimized = Minimized::Window(Window { position, size, area: minimized });
        let mut strip = Strip::default();
        strip.push(minimized.clone());
        strip.push(minimized);
        let layout = Layout {
            version: VERSION,
            main_window: None,
            main,
            windows: vec![Window { position, size, area: window }],
            minimized: strip,
            away: Vec::new(),
            known: Vec::new(),
            titles: BTreeMap::new(),
        };

        let Restored { mut dock, mut positions, mut strip, .. } =
            layout.restore(|id| id != "a", |_| false);
        let in_strip: Vec<String> = strip.panels().cloned().collect();
        for id in &in_strip {
            // Another one may have brought it back already.
            if let Some(minimized) = strip.take(id) {
                prop_assert!(dock.find_tab(id).is_none());
                let without_place = minimized.restore(&mut dock, &mut positions);
                prop_assert!(without_place.is_empty());
            }
            prop_assert!(dock.find_tab(id).is_some());
        }
        positions.apply(&mut dock);
        draw(&mut dock);

        let open = open(&dock);
        let unique: HashSet<&&str> = open.iter().collect();
        prop_assert_eq!(unique.len(), open.len());
        prop_assert!(!open.contains(&"a"));
    }

    #[test]
    fn restore____any_panel_was_away____all_are_as_before(
        main in area(),
        away in prop::sample::select(vec!["a", "b", "c", "d"]),
    ) {
        let layout = Layout {
            version: VERSION,
            main_window: None,
            main: Some(main),
            windows: Vec::new(),
            minimized: Strip::default(),
            away: Vec::new(),
            known: Vec::new(),
            titles: BTreeMap::new(),
        };
        let first = layout.clone().restore(|_| true, |_| false);
        let first = Area::of(first.dock.main_surface());

        // Without drawing, which would change shares that are too small.
        let restored = layout.restore(|id| id != away, |id| id == away);
        let size = WindowSize::default();
        let (known, titles) = (Vec::new(), BTreeMap::new());
        let (dock, strip) = (&restored.dock, &restored.strip);
        let saved = Layout::of(size, dock, strip, restored.away, frame(), known, titles);
        let back = saved.restore(|_| true, |_| false);

        // Without a place only if everything is divided as often as possible.
        if back.without_place.is_empty() {
            prop_assert_eq!(Area::of(back.dock.main_surface()), first);
        } else {
            prop_assert_eq!(back.without_place, [away]);
        }
    }

    #[test]
    fn restore____any_places_of_panels_that_were_away____can_be_drawn(
        main in prop::option::of(area()),
        areas in prop::collection::vec((area(), area(), any::<bool>(), any::<bool>()), 0..4),
        position: [f32; 2],
        size: [f32; 2],
    ) {
        let mut away = Vec::new();
        for (area, other, in_window, minimized) in areas {
            for id in ["a", "b", "c", "d"] {
                let window = Window { position, size, area: area.clone() };
                let place = if in_window {
                    Away::in_window(&window, id)
                } else {
                    Away::of(&other, id)
                };
                away.extend(place.map(|away| if minimized { away.minimized() } else { away }));
            }
        }
        let layout = Layout {
            version: VERSION,
            main_window: None,
            main,
            windows: Vec::new(),
            minimized: Strip::default(),
            away,
            known: Vec::new(),
            titles: BTreeMap::new(),
        };

        let Restored { mut dock, strip, .. } = layout.restore(|id| id != "a", |id| id == "a");
        draw(&mut dock);

        let open = open(&dock);
        let unique: HashSet<&&str> = open.iter().collect();
        prop_assert_eq!(unique.len(), open.len());
        prop_assert!(!open.contains(&"a"));
        prop_assert!(strip.panels().all(|id| !open.contains(&id.as_str())));
    }

    #[test]
    fn decode____arbitrary_bytes____does_not_panic(bytes: Vec<u8>) {
        let _ = Layout::decode(&bytes);
    }
}
