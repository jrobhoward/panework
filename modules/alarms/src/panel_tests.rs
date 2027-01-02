//! The panel, without the shell and without a source.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use historian_data::ALARM_SERVICE;
use panework::ServiceError;
use panework::testing::Harness;
use rstest::rstest;

use super::*;

const PANEL: &str = "alarms.main";

fn alarm(name: &str, state: AlarmState) -> Alarm {
    Alarm {
        name: name.to_owned(),
        state,
        value: "160".to_owned(),
        changed: Some(0),
    }
}

fn harness() -> Harness<Alarms> {
    let module = Alarms {
        zone: TimeZone::UTC,
        raised: Raised::new(Duration::from_millis(100)),
        ..Alarms::default()
    };
    Harness::with_module(module, include_str!("../module.json"))
}

/// A source with these alarms, which it also acknowledges. The test can look at them and change them.
fn serve(test: &mut Harness<Alarms>, alarms: Vec<Alarm>) -> Rc<RefCell<Vec<Alarm>>> {
    let alarms = Rc::new(RefCell::new(alarms));
    let shared = Rc::clone(&alarms);
    test.serve(ALARM_SERVICE, move |request| {
        let mut alarms = shared.borrow_mut();
        request
            .answer(ALARMS, |()| {
                let alarms = alarms.clone();
                Ok(AlarmList { alarms })
            })
            .answer(ACKNOWLEDGE, |name| {
                let alarm = alarms.iter_mut().find(|alarm| alarm.name == name);
                let Some(alarm) = alarm.filter(|alarm| alarm.state.is_new()) else {
                    return Err(ServiceError::new("there is nothing to acknowledge"));
                };
                alarm.state = AlarmState::Acknowledged;
                Ok(())
            });
    });
    alarms
}

#[test]
fn panel____several_alarms____most_urgent_ones_are_at_the_top() {
    let mut test = harness();
    let alarms = [
        ("a", AlarmState::Normal),
        ("b", AlarmState::Acknowledged),
        ("c", AlarmState::Cleared),
        ("d", AlarmState::Active),
    ];
    serve(
        &mut test,
        alarms.map(|(name, state)| alarm(name, state)).into(),
    );

    let panel = test.panel(PANEL);

    let text = panel.text();
    assert!(panel.shows("2 of 4 active, 2 to acknowledge"), "{text}");
    let names = text.lines().filter(|line| line.len() == 1);
    assert_eq!(names.collect::<Vec<_>>(), ["d", "c", "b", "a"]);
    assert!(panel.shows("1970-01-01 00:00:00"));
    assert_eq!(
        text.matches("Acknowledge\n").count() + usize::from(text.ends_with("Acknowledge")),
        2
    );
    assert_eq!(test.status().as_deref(), Some("Alarms to acknowledge: 2"));
}

#[test]
fn click____acknowledge____has_the_source_do_it() {
    let mut test = harness();
    let alarms = serve(&mut test, vec![alarm("pressure", AlarmState::Active)]);

    test.panel(PANEL).click("Acknowledge");
    assert_eq!(alarms.borrow()[0].state, AlarmState::Acknowledged);
    test.service_changed(ALARM_SERVICE);

    let mut panel = test.panel(PANEL);
    assert!(
        panel.shows("1 of 1 active, 0 to acknowledge"),
        "{}",
        panel.text()
    );
    panel.check_current();
    assert_eq!(test.status(), None);
}

/// Otherwise the second click of a double click would acknowledge an alarm that nobody has looked at.
#[test]
fn click____acknowledge____nothing_moves_until_the_pointer_leaves() {
    let mut test = harness();
    let alarms = ["a", "b", "c"].map(|name| alarm(name, AlarmState::Active));
    let alarms = serve(&mut test, alarms.into());
    let names = |test: &mut Harness<Alarms>| {
        let text = test.panel(PANEL).text();
        let names = text.lines().filter(|line| line.len() == 1);
        names.collect::<String>()
    };
    let place = test.panel(PANEL).rect().right_top() + vec2(-60.0, 48.0);

    test.panel(PANEL).click_at(place);
    alarms.borrow_mut().push(alarm("d", AlarmState::Active));
    test.service_changed(ALARM_SERVICE);
    assert_eq!(alarms.borrow()[0].state, AlarmState::Acknowledged);
    assert_eq!(names(&mut test), "abcd");
    test.panel(PANEL).click_at(place);
    assert_eq!(alarms.borrow()[1].state, AlarmState::Active);

    test.panel(PANEL).leave();
    assert_eq!(names(&mut test), "bcda");
}

/// Somebody else was faster, for example.
#[test]
fn click____source_refuses____says_why() {
    let mut test = harness();
    let alarms = serve(&mut test, vec![alarm("pressure", AlarmState::Active)]);
    test.panel(PANEL);
    alarms.borrow_mut()[0].state = AlarmState::Normal;

    test.panel(PANEL).click("Acknowledge");
    let reason = "pressure was not acknowledged: there is nothing to acknowledge.";
    assert!(test.panel(PANEL).shows(reason));
    // The next one works.
    alarms.borrow_mut()[0].state = AlarmState::Active;
    test.panel(PANEL).click("Acknowledge");

    assert!(!test.panel(PANEL).shows(reason));
}

#[test]
fn click____answer_takes_its_time____button_can_not_be_used_again() {
    let mut test = harness();
    test.panel(PANEL);
    let request = test.requests().remove(0);
    let list = AlarmList {
        alarms: vec![alarm("pressure", AlarmState::Active)],
    };
    test.answer(&request, &list);

    test.panel(PANEL).click("Acknowledge");
    test.panel(PANEL).check_current();
    let requests = test.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].read(ACKNOWLEDGE), "pressure");
    assert!(!test.panel(PANEL).widget("Acknowledge").enabled);
    test.answer(&requests[0], &());

    assert!(test.panel(PANEL).widget("Acknowledge").enabled);
}

/// The old alarms stay until the new ones are there, so that nothing flickers.
#[test]
fn service_changed____panel_is_closed____status_line_follows() {
    let mut test = harness();
    let alarms = serve(&mut test, vec![alarm("pressure", AlarmState::Normal)]);
    assert!(test.panel(PANEL).shows("0 of 1 active"));
    assert_eq!(test.status(), None);
    test.panel(PANEL).close();

    alarms.borrow_mut()[0].state = AlarmState::Active;
    test.service_changed(ALARM_SERVICE);

    assert_eq!(test.status().as_deref(), Some("Alarms to acknowledge: 1"));
}

#[test]
fn panel____no_alarms_to_be_had____says_why_and_can_try_again() {
    let mut test = harness();
    test.panel(PANEL);
    assert!(test.panel(PANEL).shows("Waiting for the alarms…"));
    let request = test.requests().remove(0);
    test.refuse(&request, "the node is away");

    let text = "There are no alarms to show: the node is away.";
    assert!(test.panel(PANEL).shows(text));
    test.panel(PANEL).click("Try again");
    let request = test.requests().remove(0);
    test.answer(&request, &"nonsense".to_owned());
    assert!(
        test.panel(PANEL)
            .shows("There are no alarms to show: the data can't be read.")
    );
    serve(&mut test, Vec::new());
    test.service_changed(ALARM_SERVICE);

    assert!(test.panel(PANEL).shows("0 of 0 active"));
}

/// The texts of the open notifications.
fn notices(test: &Harness<Alarms>) -> Vec<String> {
    let notices = test.notices().into_iter();
    notices.map(|notice| notice.text).collect()
}

#[test]
fn start____panel_was_never_open____tells_of_alarms_from_before_and_of_new_ones() {
    let mut test = harness();
    let first = alarm("first", AlarmState::Active);
    let alarms = serve(&mut test, vec![first, alarm("second", AlarmState::Normal)]);
    assert_eq!(notices(&test), ["Alarm: first: 160"]);
    assert_eq!(test.notices()[0].level, NoticeLevel::Warning);
    assert_eq!(test.status().as_deref(), Some("Alarms to acknowledge: 1"));

    alarms.borrow_mut()[1].state = AlarmState::Active;
    test.service_changed(ALARM_SERVICE);

    // It is too soon for another one.
    assert_eq!(notices(&test).len(), 1);
    test.wait_until(|test| test.notices().len() == 2);
    assert_eq!(notices(&test)[1], "Alarm: second: 160");
}

#[test]
fn start____no_node____says_nothing() {
    let mut test = harness();

    test.serve(ALARM_SERVICE, |request| {
        request.answer(ALARMS, |()| Err(ServiceError::new("no node")));
    });

    assert_eq!(notices(&test), Vec::<String>::new());
    assert_eq!(test.status(), None);
}

#[test]
fn notify____too_many_are_open____is_tried_again() {
    let mut test = harness();
    let alarms = serve(&mut test, Vec::new());
    for number in 0..20 {
        let new = alarm(&format!("{number:02}"), AlarmState::Active);
        alarms.borrow_mut().push(new);
        test.service_changed(ALARM_SERVICE);
        test.wait_until(|test| test.notices().len() == number + 1);
    }

    alarms.borrow_mut().push(alarm("last", AlarmState::Active));
    test.service_changed(ALARM_SERVICE);
    thread::sleep(Duration::from_millis(10));
    assert_eq!(test.notices().len(), 20);
    test.close_notices();

    test.wait_until(|test| !test.notices().is_empty());
    assert_eq!(notices(&test), ["Alarm: last: 160"]);
}

#[rstest]
#[case(1_798_735_253_721_000, "2026-12-31 16:40:53")]
#[case(-1, "1969-12-31 23:59:59")]
#[case(Time::MAX, "")]
fn time_text____time____is_local_or_empty(#[case] time: Time, #[case] expected: &str) {
    assert_eq!(time_text(time, &TimeZone::UTC), expected);
}
