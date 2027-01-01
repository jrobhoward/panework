//! The panel, without the shell and without a source.
#![allow(non_snake_case)]

use std::{fs, thread};

use historian_data::{SECOND, Series};
use modshell_sdk::egui::{pos2, vec2};
use modshell_sdk::testing::{DialogChoice, DialogContent, Harness};
use tempfile::TempDir;

use super::*;

const PANEL: &str = "table.main";

fn harness() -> Harness<Table> {
    Harness::new(include_str!("../module.json"))
}

fn view() -> SelectionItem {
    let view = View {
        title: "Pressure".to_owned(),
        tags: vec!["Boiler/Pressure".to_owned()],
        from: 0,
        to: 3 * SECOND,
    };
    SelectionItem {
        kind: VIEW.to_owned(),
        data: view.encode(),
    }
}

/// Three values, whatever was asked for.
fn values() -> Vec<u8> {
    let values = vec![1.5, 2.5, 3.5];
    let series = Series {
        unit: "bar".to_owned(),
        is_reduced: false,
        times: vec![0, SECOND, 2 * SECOND],
        low: values.clone(),
        high: values,
    };
    let series = vec![Some(series)];
    Values { series }.encode()
}

fn with_values() -> Harness<Table> {
    let mut test = harness();
    test.serve(SERVICE, |method, _| {
        assert_eq!(method, VALUES);
        Ok(values())
    });
    test
}

#[test]
fn panel____chart_is_selected____shows_its_values() {
    let mut test = with_values();
    let hint = "Click on a chart to see its values here.";
    assert!(test.panel(PANEL).shows(hint));

    test.select(&[view()]);

    let panel = test.panel(PANEL);
    for text in ["Pressure, bar", "Boiler", "3 rows", "2.5"] {
        assert!(panel.shows(text), "{text} is not in:\n{}", panel.text());
    }
}

#[test]
fn panel____something_else_is_selected____stays() {
    let mut test = with_values();
    test.select(&[view()]);

    let kind = "notes.note".to_owned();
    test.select(&[SelectionItem {
        kind,
        data: Vec::new(),
    }]);

    assert!(test.panel(PANEL).shows("3 rows"));
}

#[test]
fn panel____no_values_to_be_had____asks_again_only_for_the_user() {
    let mut test = harness();
    test.select(&[view()]);
    test.panel(PANEL);
    let request = test.requests().remove(0);
    test.answer(request.id, Err(ServiceError::new("the database is away")));

    let mut panel = test.panel(PANEL);
    assert!(panel.shows("There are no new values: the database is away."));
    panel.hover_at(pos2(10.0, 10.0));
    assert!(test.requests().is_empty());

    test.panel(PANEL).click("Try again");
    let request = test.requests().remove(0);
    test.answer(request.id, Ok(values()));
    assert!(test.panel(PANEL).shows("3 rows"));
}

/// This happens only with a mistake in the manifest. The user should see it all the same.
#[test]
fn panel____service_is_not_required____says_so() {
    let manifest = include_str!("../module.json").replace("historian.source", "historian.other");
    let mut test = Harness::<Table>::new(&manifest);
    test.panel(PANEL);

    test.select(&[view()]);

    let mut panel = test.panel(PANEL);
    assert!(panel.shows("There are no new values: not found."));
    panel.check_current();
}

#[test]
fn restore____saved_view____shows_the_values_again() {
    let mut test = with_values();
    test.select(&[view()]);
    let state = test.save();

    let mut test = with_values();
    test.restore(&state).unwrap();

    assert!(test.panel(PANEL).shows("3 rows"));
}

#[test]
fn save____file_is_chosen____has_every_value() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("values.csv");
    let mut test = with_values();
    test.select(&[view()]);

    test.panel(PANEL).click("Save as CSV…");
    let dialog = test.dialog().unwrap();
    test.answer_dialog(DialogChoice::File(path.clone()));
    test.wait_until(|test| !test.notices().is_empty());

    assert!(matches!(
        &dialog.content,
        DialogContent::SaveFile { file_name, .. } if file_name == "Pressure.csv"
    ));
    assert_eq!(
        test.notices()[0].text,
        "values.csv has been saved, with 3 rows."
    );
    let text = fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "time,UTC offset,Boiler/Pressure (bar)");
    assert_eq!(lines.len(), 4);
}

#[test]
fn save____directory_does_not_exist____says_so() {
    let dir = TempDir::new().unwrap();
    let mut test = with_values();
    test.select(&[view()]);

    test.command("table.save");
    let path = dir.path().join("missing").join("values.csv");
    test.answer_dialog(DialogChoice::File(path));
    test.wait_until(|test| !test.notices().is_empty());

    let text = &test.notices()[0].text;
    assert!(text.starts_with("The values were not saved:"), "{text}");
}

#[test]
fn save____dialog_is_closed____works_again() {
    let mut test = with_values();
    test.select(&[view()]);

    for _ in 0..2 {
        test.command("table.save");
        test.answer_dialog(DialogChoice::Nothing);
    }

    assert!(test.notices().is_empty() && test.dialog().is_none());
}

#[test]
fn save____another_one_is_open____is_refused() {
    let mut test = with_values();
    test.select(&[view()]);

    test.command("table.save");
    test.command("table.save");

    assert_eq!(test.notices()[0].text, "The last file is not saved yet.");
}

/// A chart of 100 seconds that moves on with the time.
fn view_that_follows() -> [SelectionItem; 2] {
    let view = View {
        title: "Pressure".to_owned(),
        tags: vec!["Boiler/Pressure".to_owned()],
        from: 0,
        to: 100 * SECOND,
    };
    let item = |kind: &str, data| SelectionItem {
        kind: kind.to_owned(),
        data,
    };
    [item(VIEW, view.encode()), item(FOLLOWS, Vec::new())]
}

/// The value at each whole second. It is another one at any other time within an hour, and no year looks like it.
fn value_at(time: Time) -> f64 {
    3000.0 + (time / SECOND).rem_euclid(6000) as f64
}

/// Waits for the next request, and answers it with a value for each whole second. Returns the last one as text.
fn answer(test: &mut Harness<Table>) -> String {
    test.wait_until(|test| {
        test.panel(PANEL);
        !test.requests().is_empty()
    });
    let pending = test.requests().remove(0);
    let request = ValuesRequest::decode(&pending.request).unwrap();
    assert_eq!(request.to - request.from, 100 * SECOND);
    assert!((now() - request.to).abs() < 5 * SECOND);
    let first = request.from.div_euclid(SECOND) + 1;
    let times: Vec<Time> = (first..).map(|second| second * SECOND).take(99).collect();
    let values: Vec<f64> = times.iter().copied().map(value_at).collect();
    let last = number(values[98]);
    let series = Series {
        unit: "bar".to_owned(),
        is_reduced: false,
        times,
        low: values.clone(),
        high: values,
    };
    let values = Values {
        series: vec![Some(series)],
    };
    test.answer(pending.id, Ok(values.encode()));
    last
}

#[test]
fn panel____chart_follows_the_time____shows_the_newest_values() {
    let mut test = harness();
    test.select(&view_that_follows());

    let first = answer(&mut test);
    assert!(test.panel(PANEL).shows(&first));
    let second = answer(&mut test);

    assert_ne!(first, second);
    let mut panel = test.panel(PANEL);
    assert!(panel.shows(&second) && panel.shows("99 rows"));
    panel.check_current();
    // The same after a restart.
    let state = test.save();
    let mut test = harness();
    test.restore(&state).unwrap();
    let third = answer(&mut test);
    assert!(test.panel(PANEL).shows(&third));
}

#[test]
fn panel____user_reads_older_values____they_stay_in_place() {
    let mut test = harness();
    test.select(&view_that_follows());
    answer(&mut test);
    let mut panel = test.panel(PANEL);
    let middle = panel.rect().center();
    panel.scroll_at(middle, vec2(0.0, 507.0));
    // The first row that can be seen as a whole goes to the top, so the first time it moves a bit.
    let last = answer(&mut test);
    let is_value = |text: &&str| text.parse::<u32>().is_ok();
    let text = test.panel(PANEL).text();
    let value = text.lines().filter(is_value).nth(5).unwrap().to_owned();
    let before = test.panel(PANEL).widget(&value).rect;

    for _ in 0..2 {
        answer(&mut test);

        let panel = test.panel(PANEL);
        assert!(!panel.shows(&last));
        assert_eq!(panel.widget(&value).rect, before);
    }

    // Selecting the chart again does not change that, and another range does not move by itself.
    test.select(&view_that_follows());
    answer(&mut test);
    assert_eq!(test.panel(PANEL).widget(&value).rect, before);
}

#[test]
fn panel____chart_stops_following____asks_only_once() {
    let mut test = harness();
    test.select(&view_that_follows());
    test.panel(PANEL);

    test.select(&[view()]);
    // The table asks for one range at a time, and has asked for the one before already.
    answer(&mut test);
    test.panel(PANEL);
    let request = test.requests().pop().unwrap();
    assert_eq!(
        ValuesRequest::decode(&request.request).unwrap().to,
        3 * SECOND
    );
    test.answer(request.id, Ok(values()));
    let frames = test.panel(PANEL).frames();
    thread::sleep(Duration::from_millis(1100));

    assert_eq!(test.panel(PANEL).frames(), frames);
    assert!(test.requests().is_empty());
}

/// States that were saved before the table could follow the time.
#[test]
fn restore____only_a_view____does_not_follow() {
    let mut test = with_values();

    test.restore(&view().data).unwrap();

    assert!(test.panel(PANEL).shows("3 rows"));
    let shown = Shown::decode(&test.save()).unwrap();
    assert!(!shown.follows);
}

#[test]
fn restore____nonsense____is_refused() {
    let mut test = harness();

    assert!(test.restore(b"nonsense").is_err());
    assert!(test.restore(b"").is_ok());
}
