//! The panel, without the shell and without a source.
#![allow(non_snake_case)]

use std::fs;

use historian_data::{SECOND, Series};
use modshell_sdk::egui::pos2;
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
