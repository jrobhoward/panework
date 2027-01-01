#![allow(non_snake_case)]

use historian_data::AlarmState::{self, Acknowledged, Active, Cleared, Normal};
use rstest::rstest;

use super::*;

fn alarm(name: &str, state: AlarmState) -> Alarm {
    Alarm {
        name: name.to_owned(),
        state,
        value: "200".to_owned(),
        changed: None,
    }
}

/// Hears of one alarm in each of these states, one after the other, and tells whatever is due. Returns how often that was.
fn told(states: &[AlarmState]) -> usize {
    let mut raised = Raised::default();
    let mut now = Instant::now();
    let mut count = 0;
    for state in states {
        raised.hear(&[alarm("a", *state)]);
        now += PAUSE;
        if let Due::Now(text) = raised.due(now) {
            assert_eq!(text, "Alarm: a: 200");
            raised.was_told(now, true);
            count += 1;
        }
    }
    count
}

#[rstest]
#[case::nothing_happens(&[Normal, Normal], 0)]
#[case::raised(&[Normal, Active, Active], 1)]
#[case::was_there_at_the_start(&[Active], 1)]
#[case::known_at_the_start(&[Acknowledged], 0)]
#[case::over_before_anybody_looked(&[Normal, Cleared], 1)]
#[case::comes_and_goes(&[Active, Cleared, Active, Cleared, Active], 1)]
#[case::again_after_somebody_knew(&[Active, Acknowledged, Normal, Active], 2)]
fn hear____states____are_told_once_until_acknowledged(
    #[case] states: &[AlarmState],
    #[case] expected: usize,
) {
    assert_eq!(told(states), expected);
}

#[test]
fn due____others_soon_after____wait_and_are_told_together() {
    let mut raised = Raised::default();
    let start = Instant::now();
    raised.hear(&[alarm("a", Active)]);
    assert_eq!(raised.due(start), Due::Now("Alarm: a: 200".to_owned()));
    raised.was_told(start, true);
    assert_eq!(raised.due(start), Due::Nothing);

    let second = Duration::from_secs(1);
    raised.hear(&[alarm("a", Active), alarm("b", Active)]);
    assert_eq!(raised.due(start + second), Due::Later(PAUSE - second));
    raised.hear(&["a", "b", "c", "d"].map(|name| alarm(name, Active)));
    // Somebody has seen this one in the panel meanwhile.
    raised.hear(&[
        alarm("a", Active),
        alarm("b", Cleared),
        alarm("c", Acknowledged),
        alarm("d", Active),
    ]);

    let text = "2 alarms:\nb: 200\nd: 200";
    assert_eq!(raised.due(start + PAUSE), Due::Now(text.to_owned()));
}

#[test]
fn due____many_at_once____names_only_some() {
    let mut raised = Raised::default();
    let mut alarms: Vec<Alarm> = (0..1000)
        .map(|number| alarm(&format!("{number:03}"), Active))
        .collect();
    alarms[1].value = String::new();
    raised.hear(&alarms);

    let Due::Now(text) = raised.due(Instant::now()) else {
        panic!("nothing is told");
    };

    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[..3], ["1000 alarms:", "000: 200", "001"]);
    assert_eq!(lines[5..], ["004: 200", "and 995 more"]);
}

#[test]
fn was_told____did_not_work____is_tried_again_after_a_pause() {
    let mut raised = Raised::default();
    let start = Instant::now();
    raised.hear(&[alarm("a", Active)]);

    raised.was_told(start, false);

    assert_eq!(raised.due(start), Due::Later(PAUSE));
    assert!(matches!(raised.due(start + PAUSE), Due::Now(_)));
}
