#![allow(non_snake_case)]

use rstest::rstest;
use serde_json::{Value, json};

use super::*;

fn info(change: impl FnOnce(&mut Value)) -> FailoverInfo {
    let mut info = json!({
        "partner": 2, "arbiter": "operator", "role": "primary", "epoch": 3, "may_run": true,
        "awaiting_confirmation": false, "partner_reachable": true, "singletons": [],
        "replication": {
            "buckets": ["a"], "commit": 9, "last": 10, "base": 0, "partner_matched": 7, "alone": false
        }
    });
    change(&mut info);
    serde_json::from_value(info).unwrap()
}

fn member(id: u32, is_witness: bool) -> Member {
    Member {
        id,
        is_witness,
        is_heard: true,
    }
}

#[rstest]
#[case::follows(|_: &mut Value| {}, Some(3), false)]
#[case::ahead(|info: &mut Value| info["replication"]["partner_matched"] = json!(11), Some(0), false)]
#[case::alone(
    |info: &mut Value| {
        info["replication"]["partner_matched"] = Value::Null;
        info["replication"]["alone"] = json!(true);
    },
    None,
    true
)]
#[case::standby(|info: &mut Value| info["role"] = json!("standby"), None, false)]
#[case::not_replicated(|info: &mut Value| info["replication"] = Value::Null, None, false)]
fn standing____replication____only_the_primary_knows_how_far_it_is(
    #[case] change: fn(&mut Value),
    #[case] behind: Option<u64>,
    #[case] is_alone: bool,
) {
    let standing = standing(&info(change)).unwrap();

    assert_eq!((standing.behind, standing.is_alone), (behind, is_alone));
    assert_eq!((standing.epoch, standing.partner), (3, 2));
}

#[test]
fn own_id____pair_and_witness____follows_from_the_partner() {
    let all = [member(1, false), member(2, false), member(3, true)];
    let standing = standing(&info(|_| {})).unwrap();

    assert_eq!(own_id(&all, Some(&standing)), Some(1));
    assert_eq!(own_id(&all, None), Some(3));
    // With a fourth node, it could be either.
    let more = [&all[..], &[member(4, false)]].concat();
    assert_eq!(own_id(&more, Some(&standing)), None);
    assert_eq!(own_id(&[], None), None);
}

#[test]
fn text____from_a_node____is_one_line_of_limited_length() {
    assert_eq!(text(" a\nb\u{7}c "), "a b c");
    let long = text(&"ä".repeat(1_000));

    assert_eq!(long.chars().count(), MAX_TEXT + 1);
    assert!(long.ends_with('…'));
}

#[test]
fn apps____names_that_are_the_same_when_shortened____is_a_valid_list() {
    let app =
        |name: String| json!({ "name": name, "version": "1", "status": "running", "instances": 1 });
    let long = "x".repeat(200);
    let list = json!([
        app(format!("{long}2")),
        app("b".into()),
        app(format!("{long}1"))
    ]);

    let apps = apps(serde_json::from_value(list).unwrap());

    assert_eq!(apps.len(), 2);
    assert!(apps.is_sorted_by(|a, b| a.name < b.name));
}
