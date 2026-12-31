#![allow(non_snake_case)]

use std::time::Instant;

use rstest::rstest;

use super::*;
use crate::bulkhead::bulkhead_tests::{TestNode, settings};

fn next(watch: &Watch) -> News {
    let start = Instant::now();
    loop {
        if let Some(news) = watch.next() {
            return news;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "nothing has happened"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

/// The states, by name.
fn states(news: News) -> Vec<(String, AlarmState)> {
    let News::Alarms(Ok(list)) = news else {
        panic!("{news:?}");
    };
    let alarms = list.alarms.into_iter();
    alarms.map(|alarm| (alarm.name, alarm.state)).collect()
}

#[test]
fn watch____alarm_is_acknowledged____has_the_new_state_at_once() {
    let node = TestNode::new();
    node.raise("pressure", "160");
    let watch = Watch::new(&settings(&node.address()), || {});
    let News::Alarms(Ok(list)) = next(&watch) else {
        panic!("there are no alarms");
    };
    let expected = Alarm {
        name: "pressure".to_owned(),
        state: AlarmState::Active,
        value: "160".to_owned(),
        changed: Some(1_700_000_000_123_000),
    };
    assert_eq!(list.alarms, [expected]);

    let start = Instant::now();
    watch.acknowledge(7, "pressure".to_owned());

    assert_eq!(next(&watch), News::Acknowledged(7, Ok(())));
    let acknowledged = [("pressure".to_owned(), AlarmState::Acknowledged)];
    assert_eq!(states(next(&watch)), acknowledged);
    assert!(start.elapsed() < PERIOD / 2);
    watch.acknowledge(8, "pressure".to_owned());
    let News::Acknowledged(8, Err(reason)) = next(&watch) else {
        panic!("it was acknowledged twice");
    };
    assert!(
        reason.contains("409: alarm pressure has nothing"),
        "{reason}"
    );
}

#[test]
fn watch____node_can_not_answer____says_so_once_and_goes_on() {
    let node = TestNode::new();
    node.change(|state| state.refusal = Some((502, "the app has crashed".to_owned())));
    let watch = Watch::new(&settings(&node.address()), || {});
    let reason = "the node has answered 502: the app has crashed";
    assert_eq!(next(&watch), News::Alarms(Err(reason.to_owned())));

    thread::sleep(PERIOD + PERIOD / 2);
    assert_eq!(watch.next(), None);
    node.change(|state| state.refusal = None);

    assert_eq!(states(next(&watch)), []);
}

#[rstest]
#[case("pump-1-pressure", "pump-1-pressure")]
#[case("a/b c?", "a%2Fb%20c%3F")]
#[case("é", "%C3%A9")]
fn encoded____name____is_one_part_of_a_path(#[case] name: &str, #[case] expected: &str) {
    assert_eq!(encoded(name), expected);
}

#[test]
fn from____never_changed____has_no_time() {
    let json = r#"{ "alarms": { "a": { "status": "normal", "value": null, "changed_ms": 0 },
        "b": { "status": "cleared", "value": "1", "changed_ms": 18446744073709551615 } } }"#;

    let list = AlarmList::from(serde_json::from_str::<Answer>(json).unwrap());

    assert!(list.alarms.iter().all(|alarm| alarm.changed.is_none()));
    assert_eq!(list.alarms[1].state, AlarmState::Cleared);
}
