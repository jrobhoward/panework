#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn alarm(name: &str, state: AlarmState) -> Alarm {
    Alarm {
        name: name.to_owned(),
        state,
        value: "7".to_owned(),
        changed: Some(1),
    }
}

/// Modules are built at different times, so these bytes may only change with the version of the service.
#[rstest]
#[case(AlarmState::Active, 0)]
#[case(AlarmState::Cleared, 1)]
#[case(AlarmState::Acknowledged, 2)]
#[case(AlarmState::Normal, 3)]
fn encode____alarm____has_pinned_bytes(#[case] state: AlarmState, #[case] number: u8) {
    let mut list = AlarmList {
        alarms: vec![alarm("a", state)],
    };

    assert_eq!(list.encode().unwrap(), [1, 1, b'a', number, 1, b'7', 1, 2]);
    list.alarms[0].changed = None;
    assert_eq!(list.encode().unwrap(), [1, 1, b'a', number, 1, b'7', 0]);
    assert_eq!(AlarmList::decode(&list.encode().unwrap()), Ok(list));
}

#[test]
fn decode____name_is_there_twice____is_refused() {
    let list = AlarmList {
        alarms: vec![
            alarm("a", AlarmState::Active),
            alarm("a", AlarmState::Normal),
        ],
    };

    assert!(AlarmList::decode(&list.encode().unwrap()).is_err());
}

proptest! {
    #[test]
    fn decode____any_bytes____never_panics(bytes: Vec<u8>) {
        let _ = AlarmList::decode(&bytes);
    }
}
