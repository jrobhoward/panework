//! The panel, without the shell and without a source.
#![allow(non_snake_case)]

use historian_data::SERVICE;
use panework::egui::{Key, Modifiers, pos2};
use panework::testing::{Harness, TestPanel};

use super::*;

const PANEL: &str = "tags.main";

fn harness() -> Harness<Tags> {
    Harness::new(include_str!("../module.json"))
}

fn tags() -> TagList {
    let tags = [
        ("Line 1/Boiler/Pressure", "bar", "Pressure in the boiler"),
        ("Line 1/Boiler/Temperature", "°C", ""),
        ("Line 1/Speed", "", "Of the belt"),
    ];
    let tags = tags.map(|(name, unit, description)| Tag {
        name: name.to_owned(),
        unit: unit.to_owned(),
        description: description.to_owned(),
    });
    TagList { tags: tags.into() }
}

fn with_tags() -> Harness<Tags> {
    let mut test = harness();
    test.serve(SERVICE, |request| {
        request.answer(TAGS, |()| Ok(tags()));
    });
    test
}

/// The names of the selected tags.
fn selected(test: &Harness<Tags>) -> Vec<String> {
    let selection = test.selection().into_iter();
    let tags = selection.filter(|item| item.kind == TAG);
    tags.map(|item| String::from_utf8(item.data).unwrap())
        .collect()
}

fn find(panel: &mut TestPanel<'_, Tags>, text: &str) {
    panel.standard_command(StandardCommand::Find);
    panel.type_text(text);
}

#[test]
fn panel____tags_come_later____says_that_it_waits() {
    let mut test = harness();
    assert!(test.panel(PANEL).shows("Waiting for the tags…"));

    let request = test.requests().remove(0);
    test.answer(&request, &tags());

    let panel = test.panel(PANEL);
    assert!(panel.shows("Pressure") && panel.shows("3 tags"));
    assert!(!panel.shows("Waiting"));
}

#[test]
fn panel____no_tags_to_be_had____asks_again_only_for_the_user() {
    let mut test = harness();
    test.panel(PANEL);
    let request = test.requests().remove(0);
    test.refuse(&request, "the database is away");
    let mut panel = test.panel(PANEL);
    assert!(panel.shows("There are no tags: the database is away."));
    panel.hover_at(pos2(10.0, 10.0));
    assert!(test.requests().is_empty());

    test.panel(PANEL).click("Try again");

    assert_eq!(test.requests().len(), 1);
}

#[test]
fn service_changed____while_asking____takes_only_the_new_answer() {
    let mut test = harness();
    test.panel(PANEL);
    test.service_changed(SERVICE);
    let requests = test.requests();
    assert_eq!(requests.len(), 2);

    test.answer(&requests[1], &tags());
    test.answer(&requests[0], &TagList::default());

    assert!(test.panel(PANEL).shows("3 tags"));
}

#[test]
fn click____tag_or_folder____selects_all_that_it_stands_for() {
    let mut test = with_tags();

    test.panel(PANEL).click("Pressure");
    assert_eq!(selected(&test), ["Line 1/Boiler/Pressure"]);
    assert!(test.panel(PANEL).shows("Pressure in the boiler, bar"));

    test.panel(PANEL).click("Boiler");
    let boiler = ["Line 1/Boiler/Pressure", "Line 1/Boiler/Temperature"];
    assert_eq!(selected(&test), boiler);
    assert!(test.panel(PANEL).shows("2 of 3 tags"));
}

#[test]
fn double_click____tag____has_a_chart_opened() {
    let mut test = with_tags();
    test.panel(PANEL).double_click("Speed");
    assert!(test.panel(PANEL).shows("That did not work: not found."));

    test.allow_command("trend.new");
    test.panel(PANEL).double_click("Speed");

    assert_eq!(test.take_commands(), ["trend.new"]);
    assert_eq!(selected(&test), ["Line 1/Speed"]);
    assert!(!test.panel(PANEL).shows("That did not work"));
}

#[test]
fn drag____tag_or_folder____takes_the_names_along() {
    let mut test = with_tags();
    let mut panel = test.panel(PANEL);

    let one = panel.drag("Speed", pos2(400.0, 300.0)).unwrap();
    let two = panel.drag("Boiler", pos2(400.0, 300.0)).unwrap();

    assert_eq!(one.label, "Line 1/Speed");
    assert_eq!(two.label, "2 tags");
    let kinds: Vec<&str> = two.items.iter().map(|item| item.kind.as_str()).collect();
    assert_eq!(kinds, [TAG, TAG, kind::TEXT]);
    assert_eq!(
        two.items[2].data,
        b"Line 1/Boiler/Pressure\nLine 1/Boiler/Temperature"
    );
}

#[test]
fn find____part_of_a_name____leaves_what_matches() {
    let mut test = with_tags();
    let mut panel = test.panel(PANEL);

    find(&mut panel, "temp");
    assert!(panel.shows("Temperature") && !panel.shows("Speed"));

    find(&mut panel, "x");
    assert!(panel.shows("No tag has this name."));
}

#[test]
fn right_click____tag_or_folder____selects_it_for_the_menu() {
    let mut test = with_tags();
    test.panel(PANEL).click("Speed");

    test.panel(PANEL).right_click("Pressure");
    assert_eq!(selected(&test), ["Line 1/Boiler/Pressure"]);
    assert!(test.panel(PANEL).shows("Pressure in the boiler, bar"));
    assert!(!test.panel(PANEL).shows("That did not work"));

    test.panel(PANEL).right_click("Boiler");
    let boiler = ["Line 1/Boiler/Pressure", "Line 1/Boiler/Temperature"];
    assert_eq!(selected(&test), boiler);

    // The tree goes on from there.
    test.panel(PANEL).press_key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(selected(&test), ["Line 1/Boiler/Pressure"]);
}

#[test]
fn long_touch____tag____selects_it_for_the_menu() {
    let mut test = with_tags();

    test.panel(PANEL).long_touch("Pressure");

    assert_eq!(selected(&test), ["Line 1/Boiler/Pressure"]);
    assert!(!test.panel(PANEL).shows("That did not work"));
}

#[test]
fn right_click____one_of_several_selected____keeps_all() {
    let mut test = with_tags();
    let mut panel = test.panel(PANEL);
    panel.click("Boiler");

    panel.right_click("Boiler");
    assert_eq!(selected(&test).len(), 2);

    // This one is not selected by itself.
    test.panel(PANEL).right_click("Temperature");
    assert_eq!(selected(&test), ["Line 1/Boiler/Temperature"]);
}

#[test]
fn right_click____beside_the_tags____leaves_the_selection() {
    let mut test = with_tags();
    test.panel(PANEL).click("Speed");

    test.panel(PANEL).right_click_at(pos2(400.0, 400.0));

    assert_eq!(selected(&test), ["Line 1/Speed"]);
    assert!(!test.panel(PANEL).shows("That did not work"));
}
