#![allow(non_snake_case)]

use rstest::rstest;
use serde_json::json;

use super::*;
use crate::watch;

/// A cluster with the node `beta`, which has the number 2.
fn cluster() -> Cluster {
    let contact = crate::contacts::Contact {
        name: "beta".to_owned(),
        id: Some(2),
        address: String::new(),
        key: bulkhead_keys::generate_key().unwrap().1,
    };
    Cluster {
        nodes: vec![watch::unknown(&contact)],
        ..Cluster::default()
    }
}

#[rstest]
#[case(json!({ "kind": "member", "event": "down", "node": 2 }), "Counts beta as down")]
#[case(json!({ "kind": "member", "event": "joined", "node": 7 }), "node 7 has joined")]
#[case(json!({ "kind": "member", "event": "left", "node": "x" }), "a node has left")]
#[case(
    json!({ "kind": "member", "event": "path_silent", "node": 2, "path": "serial" }),
    "Hears nothing from beta on the path serial"
)]
#[case(json!({ "kind": "member", "event": "new", "node": 2 }), "member new node=2")]
#[case(
    json!({ "kind": "failover", "event": "leadership", "role": "standby", "epoch": 4 }),
    "Is the standby, in epoch 4"
)]
#[case(
    json!({ "kind": "failover", "event": "leadership", "role": "standby", "awaiting_confirmation": true }),
    "Waits for somebody to confirm that its partner is gone"
)]
#[case(json!({ "kind": "audit", "event": "stop", "app": "ledger" }), "ledger was stopped")]
#[case(
    json!({ "kind": "audit", "event": "deploy", "app": "ledger", "version": "1.2.0" }),
    "audit deploy app=ledger version=1.2.0"
)]
#[case(json!({ "kind": "node", "event": "lagged", "missed": 12 }), "12 events were missed")]
#[case(json!({ "kind": "instance", "event": "exit" }), "An instance of ? has ended: ?")]
fn describe____event____is_a_sentence(#[case] event: Value, #[case] expected: &str) {
    let mut event = event;
    event["time_ms"] = json!(1);
    let event: Event = serde_json::from_value(event).unwrap();

    assert_eq!(describe(&event, &cluster()), expected);
}
