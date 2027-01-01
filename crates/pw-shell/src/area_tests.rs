#![allow(non_snake_case)]

use super::*;

fn tabs(panels: &[&str]) -> Area {
    Area::Tabs {
        panels: panels.iter().map(|id| (*id).to_owned()).collect(),
        active: 0,
    }
}

fn split(columns: bool, fraction: f32, first: Area, second: Area) -> Area {
    Area::Split {
        columns,
        fraction,
        parts: Box::new((first, second)),
    }
}

/// The panel `a` on the left, and `b` above `c` on the right.
fn sample() -> Area {
    let right = split(false, 0.6, tabs(&["b"]), tabs(&["c"]));
    split(true, 0.3, tabs(&["a"]), right)
}

fn without(area: Area, gone: &[&str]) -> Area {
    area.retain(&mut |id| !gone.contains(&id.as_str())).unwrap()
}

#[test]
fn insert____all_neighbours_are_there____is_where_it_was() {
    let neighbours = sample().neighbours("b").unwrap();
    let mut area = without(sample(), &["b"]);

    let result = area.insert(tabs(&["b"]), &neighbours);

    assert_eq!(result, Ok(()));
    assert_eq!(area, sample());
}

#[test]
fn insert____nearest_neighbour_is_gone____takes_its_room_too() {
    let neighbours = sample().neighbours("b").unwrap();
    let mut area = without(sample(), &["b", "c"]);

    let result = area.insert(tabs(&["b"]), &neighbours);

    assert_eq!(result, Ok(()));
    assert_eq!(area, split(true, 0.3, tabs(&["a"]), tabs(&["b"])));
}

#[test]
fn insert____neighbour_was_moved____follows_it() {
    let neighbours = sample().neighbours("b").unwrap();
    // `c` is a tab beside `x` now.
    let mut area = split(true, 0.5, tabs(&["x", "c"]), tabs(&["a"]));

    let result = area.insert(tabs(&["b"]), &neighbours);

    assert_eq!(result, Ok(()));
    let left = split(false, 0.6, tabs(&["b"]), tabs(&["x", "c"]));
    assert_eq!(area, split(true, 0.5, left, tabs(&["a"])));
}

#[test]
fn insert____no_neighbour_left____gives_it_back() {
    let neighbours = sample().neighbours("b").unwrap();
    let mut area = tabs(&["x"]);

    let result = area.insert(tabs(&["b"]), &neighbours);

    assert_eq!(result, Err(tabs(&["b"])));
    assert_eq!(area, tabs(&["x"]));
}

#[test]
fn insert____divided_too_often____gives_it_back() {
    let mut area = tabs(&["0"]);
    for depth in 1..=MAX_DEPTH {
        area = split(true, 0.5, tabs(&[&depth.to_string()]), area);
    }
    let neighbours = split(true, 0.5, tabs(&["x"]), tabs(&["0"])).neighbours("x");

    let result = area.insert(tabs(&["x"]), &neighbours.unwrap());

    assert_eq!(result, Err(tabs(&["x"])));
    assert_eq!(area.depth(), MAX_DEPTH);
}

#[test]
fn neighbours____panel_is_not_here____is_none() {
    let area = sample();

    let neighbours = area.neighbours("x");

    assert_eq!(neighbours, None);
}
