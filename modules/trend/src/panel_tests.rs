//! The charts, without the shell and without a source.
#![allow(non_snake_case)]

use historian_data::{SECOND, SERVICE, Series, Values, ValuesRequest};
use panework::egui::{Key, Modifiers, vec2};
use panework::testing::Harness;

use super::*;

const FIRST: &str = "trend.chart#1";
const PRESSURE: &str = "Boiler/Pressure";
const HOUR: Time = 3600 * SECOND;

fn harness() -> Harness<Trend> {
    Harness::new(include_str!("../module.json"))
}

/// Has three values for each tag. The second one is in the middle, and goes on until the end.
fn values(request: &ValuesRequest) -> Values {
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
    Values {
        series: series.collect(),
    }
}

fn serve(test: &mut Harness<Trend>) {
    test.serve(SERVICE, |request| {
        request.answer(VALUES, |request| Ok(values(&request)));
    });
}

/// Answers the oldest request.
fn answer(test: &mut Harness<Trend>) {
    let request = test.requests().remove(0);
    test.answer(&request, &values(&request.read(VALUES)));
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
        serve(&mut test);
    }
    test.select(&[tag(PRESSURE)]);
    test.command("trend.new");
    test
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
    test.answer(&first[0], &values(&first[0].read(VALUES)));
    let second = test.requests();

    assert_eq!((first.len(), second.len()), (1, 1));
    let (first, second) = (first[0].read(VALUES), second[0].read(VALUES));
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

/// What is under the fingers stays there.
#[test]
fn pinch____on_the_plot____zooms_in_and_out_again() {
    let mut test = with_chart(true);
    let place = test.panel(FIRST).rect().center();
    test.panel(FIRST).click("8 hours");
    let before = selected(&test);

    test.panel(FIRST).pinch_at(place, 2.0);
    test.panel(FIRST).check_current();
    test.panel(FIRST).drag_at(place, place);
    let near = selected(&test);
    test.panel(FIRST).pinch_at(place, 0.5);
    test.panel(FIRST).drag_at(place, place);
    let after = selected(&test);

    let is_close = |a: Time, b: Time| (a - b).abs() < HOUR / 20;
    assert!(is_close(near.to - near.from, 4 * HOUR), "{near:?}");
    assert!(before.from < near.from && near.to < before.to);
    assert!(is_close(after.from, before.from) && is_close(after.to, before.to));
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
    test.refuse(&request, "the database is away");

    let mut panel = test.panel(FIRST);
    assert!(panel.shows("There are no new values: the database is away."));
    let place = panel.rect().center();
    panel.hover_at(place);
    assert!(test.requests().is_empty());

    test.panel(FIRST).click("Try again");
    answer(&mut test);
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
    answer(&mut test);
    assert!(test.requests().is_empty());

    test.service_changed(SERVICE);

    assert_eq!(test.requests()[0].read(VALUES).tags, [PRESSURE]);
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
    serve(&mut test);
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

#[test]
fn long_touch____chart____has_the_same_menu() {
    let mut test = with_chart(true);
    let place = test.panel(FIRST).rect().center();

    test.panel(FIRST).long_touch_at(place);

    assert_eq!(test.menu().unwrap(), ["trend.copy"]);
}

/// Opens the page for the chart, which has to be used for that.
fn select_chart(test: &mut Harness<Trend>, panel_id: &str) {
    let place = test.panel(panel_id).rect().center();
    test.panel(panel_id).click_at(place);
    assert_eq!(test.properties_pages(), [PROPERTIES]);
}

fn enter(test: &mut Harness<Trend>, field: &str, text: &str) {
    let mut page = test.panel(PROPERTIES);
    page.click(field);
    page.press_key(Key::A, Modifiers::COMMAND);
    page.type_text(text);
}

#[test]
fn properties____times_are_typed____chart_shows_them_and_others_hear_of_it() {
    let mut test = with_chart(true);
    select_chart(&mut test, FIRST);
    let before = selected(&test);

    // Later than the end, which follows.
    enter(&mut test, "Start", "2030-05-06 07:00");
    test.panel(PROPERTIES)
        .press_key(Key::Enter, Modifiers::NONE);
    assert!(
        test.panel(PROPERTIES)
            .shows("The start has to be before the end.")
    );
    assert_eq!(selected(&test), before);
    enter(&mut test, "End", "2030-05-06 08:30:15");
    test.panel(PROPERTIES)
        .press_key(Key::Enter, Modifiers::NONE);

    let view = selected(&test);
    assert_eq!(view.to - view.from, HOUR + 30 * 60 * SECOND + 15 * SECOND);
    assert!(!test.panel(PROPERTIES).shows("The start has to"));
    let mut chart = test.panel(FIRST);
    assert!(
        chart.shows("2030-05-06 07:00:00 – 08:30:15"),
        "{}",
        chart.text()
    );
    chart.check_current();
}

#[test]
fn properties____chart_is_moved____page_shows_the_new_time() {
    let mut test = with_chart(true);
    select_chart(&mut test, FIRST);
    let before = test.panel(PROPERTIES).widget("Start").value;

    test.panel(FIRST).click("−");

    let mut page = test.panel(PROPERTIES);
    page.check_current();
    assert_ne!(page.widget("Start").value, before);
}

#[test]
fn properties____other_chart_is_used____times_count_for_the_one_before() {
    let mut test = with_chart(true);
    test.command("trend.new");
    select_chart(&mut test, FIRST);
    enter(&mut test, "Start", "2001-02-03 04:05");

    select_chart(&mut test, "trend.chart#2");

    assert!(test.panel(FIRST).shows("2001-02-03 04:05:00"));
    assert!(!test.panel("trend.chart#2").shows("2001-02-03"));
    assert!(
        !test
            .panel(PROPERTIES)
            .widget("Start")
            .value
            .contains("2001")
    );
    // The same if something else is selected.
    enter(&mut test, "Start", "2002-03-04 05:06");
    test.select(&[tag("Other")]);
    assert!(test.panel("trend.chart#2").shows("2002-03-04 05:06:00"));
}

#[test]
fn properties____chart_follows_the_time____others_are_told() {
    let mut test = with_chart(true);
    select_chart(&mut test, FIRST);
    assert_eq!(test.selection().len(), 1);

    test.panel(PROPERTIES).click("Move on with the time");

    let kinds: Vec<_> = test.selection().into_iter().map(|item| item.kind).collect();
    assert_eq!(kinds, [VIEW, FOLLOWS]);
    // A copy does the same.
    test.command("trend.copy");
    select_chart(&mut test, "trend.chart#2");
    assert_eq!(test.selection().len(), 2);
    test.panel("trend.chart#2").click("Now");
    assert_eq!(test.selection().len(), 1);
}

#[test]
fn properties____chart_was_closed____says_so() {
    let mut test = with_chart(true);
    select_chart(&mut test, FIRST);
    enter(&mut test, "Start", "nonsense");

    test.panel(FIRST).close();

    assert!(
        test.panel(PROPERTIES)
            .shows("The chart is not open any more.")
    );
}

#[test]
fn help____command_is_used____shows_the_text() {
    let mut test = harness();

    test.command("trend.help");

    let panel = test.panel(HELP);
    assert!(panel.shows("Open a chart"), "{}", panel.text());
    assert!(!panel.shows("##"));
}

#[test]
fn help____number_of_tags____is_the_real_one() {
    assert!(HELP_TEXT.contains(&format!("up to {MAX_LINES} tags")));
}
