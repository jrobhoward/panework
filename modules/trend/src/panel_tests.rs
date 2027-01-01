//! The charts, without the shell and without a source.
#![allow(non_snake_case)]

use historian_data::{SECOND, Series, ValuesRequest};
use modshell_sdk::egui::vec2;
use modshell_sdk::testing::{Harness, PendingRequest};

use super::*;

const FIRST: &str = "trend.chart#1";
const PRESSURE: &str = "Boiler/Pressure";
const HOUR: Time = 3600 * SECOND;

fn harness() -> Harness<Trend> {
    Harness::new(include_str!("../module.json"))
}

/// Has three values for each tag. The second one is in the middle, and goes on until the end.
fn answer(method: &str, request: &[u8]) -> Result<Vec<u8>, ServiceError> {
    assert_eq!(method, VALUES);
    let request = ValuesRequest::decode(request).unwrap();
    let series = request.tags.iter().map(|_| {
        Some(Series {
            unit: "bar".to_owned(),
            is_reduced: false,
            times: vec![
                request.from,
                i64::midpoint(request.from, request.to),
                request.to,
            ],
            low: vec![1.0, 3.0, 2.0],
            high: vec![1.0, 3.0, 2.0],
        })
    });
    let series = series.collect();
    Ok(Values { series }.encode())
}

fn tag(name: &str) -> SelectionItem {
    SelectionItem {
        kind: TAG.to_owned(),
        data: name.as_bytes().to_vec(),
    }
}

/// With a chart of the pressure. Values are there if `has_values` says so.
fn with_chart(has_values: bool) -> Harness<Trend> {
    let mut test = harness();
    if has_values {
        test.serve(SERVICE, answer);
    }
    test.select(&[tag(PRESSURE)]);
    test.command("trend.new");
    test
}

fn wanted(request: &PendingRequest) -> ValuesRequest {
    ValuesRequest::decode(&request.request).unwrap()
}

/// What the chart that was used last shows.
fn selected(test: &Harness<Trend>) -> View {
    let selection = test.selection();
    assert_eq!(selection[0].kind, VIEW);
    View::decode(&selection[0].data).unwrap()
}

#[test]
fn new____tags_are_selected____shows_them() {
    let mut test = with_chart(true);

    let panel = test.panel(FIRST);

    assert_eq!(panel.title(), "Pressure");
    assert!(panel.shows(PRESSURE), "{}", panel.text());
    assert!(!panel.shows("There are no new values"));
}

#[test]
fn new____nothing_is_selected____says_what_to_do() {
    let mut test = harness();

    test.command("trend.new");

    assert!(test.panel(FIRST).shows("Drag tags here."));
    assert!(test.requests().is_empty());
}

#[test]
fn drop____tags____are_added_up_to_the_limit() {
    let mut test = with_chart(true);
    let mut panel = test.panel(FIRST);
    let place = panel.rect().center();

    assert!(panel.drop_at(place, &[tag("Speed")]));
    assert!(panel.shows("Speed"));
    let others: Vec<SelectionItem> = (0..7).map(|i| tag(&format!("Tag {i}"))).collect();
    panel.drop_at(place, &others);

    assert!(panel.shows("Tag 5") && !panel.shows("Tag 6"));
    assert_eq!(
        test.notices()[0].text,
        "A chart shows 8 tags at most. 1 had no place."
    );
}

#[test]
fn drop____something_else____is_not_accepted() {
    let mut test = with_chart(true);
    let mut panel = test.panel(FIRST);
    let place = panel.rect().center();

    let kind = "text".to_owned();
    let data = b"Speed".to_vec();

    assert!(!panel.drop_at(place, &[SelectionItem { kind, data }]));
}

#[test]
fn click____remove____leaves_an_empty_chart() {
    let mut test = with_chart(true);

    test.panel(FIRST).click("×");

    assert!(test.panel(FIRST).shows("Drag tags here."));
    assert!(selected(&test).tags.is_empty());
}

/// A chart asks for one thing at a time, so that a slow source does not fall behind.
#[test]
fn click____length____asks_for_that_much_once_it_has_an_answer() {
    let mut test = with_chart(false);

    test.panel(FIRST).click("Day");
    test.panel(FIRST).click("8 hours");
    let first = test.requests();
    test.answer(first[0].id, answer(VALUES, &first[0].request));
    let second = test.requests();

    assert_eq!((first.len(), second.len()), (1, 1));
    let (first, second) = (wanted(&first[0]), wanted(&second[0]));
    assert_eq!(first.to - first.from, HOUR);
    assert_eq!(second.to - second.from, 8 * HOUR);
    assert_eq!(second.tags, [PRESSURE]);
    assert_eq!(selected(&test).to, second.to);
}

/// The legend is drawn before the plot, so it needs another frame.
#[test]
fn hover____plot____legend_shows_the_value_there() {
    let mut test = with_chart(true);
    let mut panel = test.panel(FIRST);
    let middle = panel.rect().center();
    assert!(panel.shows("3 bar"));

    // In the first half, the value is another one.
    panel.hover_at(middle - vec2(200.0, 0.0));
    assert!(panel.shows("1 bar"), "{}", panel.text());
    panel.check_current();

    let title = panel.widget(PRESSURE).rect.center();
    panel.hover_at(title);
    assert!(panel.shows("3 bar"));
    panel.check_current();
}

#[test]
fn wheel_and_drag____on_the_plot____change_the_time_range() {
    let mut test = with_chart(true);
    let mut panel = test.panel(FIRST);
    let place = panel.rect().center();
    panel.click("8 hours");
    let before = selected(&test);

    test.panel(FIRST).scroll_at(place, vec2(0.0, 100.0));
    test.panel(FIRST).check_current();
    test.panel(FIRST).drag_at(place, place);
    let zoomed = selected(&test);
    test.panel(FIRST).drag_at(place, place + vec2(200.0, 0.0));
    let moved = selected(&test);

    test.panel(FIRST).check_current();
    assert!(before.from < zoomed.from && zoomed.to < before.to);
    assert!(moved.from < zoomed.from);
}

#[test]
fn now____is_on____goes_on_until_the_user_moves_the_chart() {
    let mut test = with_chart(true);
    let place = test.panel(FIRST).rect().center();
    test.panel(FIRST).click("Now");
    // With a shorter range, it moves every second.
    for _ in 0..3 {
        test.panel(FIRST).click("+");
    }
    let before = selected(&test);

    let text = test.panel(FIRST).text();
    test.wait_until(|test| test.panel(FIRST).text() != text);
    assert_eq!(test.panel(FIRST).widget("Now").on, Some(true));
    // Another module can have selected something meanwhile.
    assert_eq!(selected(&test), before);

    test.panel(FIRST).drag_at(place, place + vec2(200.0, 0.0));
    assert_eq!(test.panel(FIRST).widget("Now").on, Some(false));
    let frames = test.panel(FIRST).frames();
    test.pass(Duration::from_secs(5));
    assert_eq!(test.panel(FIRST).frames(), frames);
}

#[test]
fn values____not_to_be_had____are_asked_for_again_only_by_the_user() {
    let mut test = with_chart(false);
    let request = test.requests().remove(0);
    test.answer(request.id, Err(ServiceError::new("the database is away")));

    let mut panel = test.panel(FIRST);
    assert!(panel.shows("There are no new values: the database is away."));
    let place = panel.rect().center();
    panel.hover_at(place);
    assert!(test.requests().is_empty());

    test.panel(FIRST).click("Try again");
    let request = test.requests().remove(0);
    test.answer(request.id, answer(&request.method, &request.request));
    assert!(!test.panel(FIRST).shows("There are no new values"));
}

/// This happens only with a mistake in the manifest. The user should see it all the same.
#[test]
fn values____service_is_not_required____says_so() {
    let manifest = include_str!("../module.json").replace("historian.source", "historian.other");
    let mut test = Harness::<Trend>::new(&manifest);
    test.select(&[tag(PRESSURE)]);

    test.command("trend.new");

    assert!(
        test.panel(FIRST)
            .shows("There are no new values: not found.")
    );
    test.panel(FIRST).check_current();
}

#[test]
fn service_changed____other_values____are_asked_for() {
    let mut test = with_chart(false);
    let request = test.requests().remove(0);
    test.answer(request.id, answer(&request.method, &request.request));
    assert!(test.requests().is_empty());

    test.service_changed(SERVICE);

    assert_eq!(wanted(&test.requests()[0]).tags, [PRESSURE]);
}

#[test]
fn copy____chart_was_used____has_the_same_range() {
    let mut test = with_chart(true);
    test.panel(FIRST).click("Day");
    let first = selected(&test);

    test.command("trend.copy");
    test.panel("trend.chart#2").click("+");
    let second = selected(&test);

    assert_eq!(second.tags, first.tags);
    // The button shows half as much around the same middle.
    assert_eq!(second.to - second.from, 12 * HOUR);
    assert_eq!(second.from + second.to, first.from + first.to);
}

#[test]
fn restore____program_starts_again____has_the_same_charts() {
    let mut test = with_chart(true);
    let state = test.save();

    let mut test = harness();
    test.serve(SERVICE, answer);
    test.restore(&state).unwrap();
    assert!(test.panel(FIRST).shows(PRESSURE));
    assert_eq!(test.save(), state);

    test.panel(FIRST).close();
    assert_eq!(test.save(), b"{}");
}

#[test]
fn right_click____chart____has_a_menu_for_what_it_shows() {
    let mut test = with_chart(true);
    test.panel(FIRST).click("Day");
    let place = test.panel(FIRST).rect().center();
    test.select(&[tag("Another tag")]);

    test.panel(FIRST).right_click_at(place);

    assert_eq!(test.menu().unwrap(), ["trend.copy"]);
    let view = selected(&test);
    test.choose("trend.copy");
    test.panel("trend.chart#2").click("+");
    let copy = selected(&test);
    assert_eq!(copy.tags, view.tags);
    assert!(copy.to - copy.from < view.to - view.from);
}
