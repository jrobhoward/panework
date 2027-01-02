#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// A pair and its witness, as they usually are.
pub(crate) fn cluster() -> Cluster {
    let members = [1, 2, 3].map(|id| Member {
        id,
        is_witness: id == 3,
        is_heard: true,
    });
    let node = |id: u32, name: &str, role: Option<Role>| Node {
        name: name.to_owned(),
        id: Some(id),
        address: format!("127.0.0.1:{id}"),
        link: Link::Connected,
        problem: None,
        members: members.to_vec(),
        standing: role.map(|role| Standing {
            role,
            epoch: 4,
            partner: 3 - id,
            awaits_confirmation: false,
            behind: (role == Role::Primary).then_some(0),
            is_alone: false,
        }),
        apps: vec![App {
            name: "ledger".to_owned(),
            version: "1.0.0".to_owned(),
            status: "running".to_owned(),
            instances: 2,
        }],
    };
    Cluster {
        problem: None,
        nodes: vec![
            node(1, "alpha", Some(Role::Primary)),
            node(2, "beta", Some(Role::Standby)),
            node(3, "gamma", None),
        ],
        events: vec![Event {
            time: 1_000,
            node: "alpha".to_owned(),
            text: "is now the primary".to_owned(),
        }],
    }
}

#[test]
fn decode____encoded____is_the_same() {
    let cluster = cluster();

    let decoded = Cluster::decode(&cluster.encode().unwrap());

    assert_eq!(decoded, Ok(cluster));
}

/// Other modules read these bytes. If this test fails, the service needs a new major version.
#[test]
fn encode____small_cluster____has_pinned_bytes() {
    let mut cluster = cluster();
    cluster.nodes.truncate(1);
    cluster.nodes[0].members.truncate(1);
    cluster.nodes[0].link = Link::Lost {
        reason: "x".to_owned(),
        since: 1,
    };

    let bytes = cluster.encode().unwrap();

    let expected: &[u8] =
        b"\x00\x01\x05alpha\x01\x01\x0b127.0.0.1:1\x02\x01x\x02\x00\x01\x01\x00\x01\
        \x01\x00\x04\x02\x00\x01\x00\x00\x01\x06ledger\x051.0.0\x07running\x02\
        \x01\xd0\x0f\x05alpha\x12is now the primary";
    assert_eq!(bytes, expected);
}

#[rstest]
#[case::names(|cluster: &mut Cluster| "alpha".clone_into(&mut cluster.nodes[1].name), "two nodes have the same name")]
#[case::events(
    |cluster: &mut Cluster| cluster.events = vec![cluster.events[0].clone(); MAX_EVENTS + 1],
    "there are too many events"
)]
#[case::apps(
    |cluster: &mut Cluster| {
        let app = cluster.nodes[0].apps[0].clone();
        cluster.nodes[0].apps.push(app);
    },
    "the apps are not sorted by name"
)]
#[case::nodes(
    |cluster: &mut Cluster| {
        let node = cluster.nodes[0].clone();
        let named = |i: usize| Node { name: i.to_string(), ..node.clone() };
        cluster.nodes = (0..=MAX_NODES).map(named).collect();
    },
    "there are too many nodes"
)]
fn decode____broken_promise____says_which(
    #[case] break_it: fn(&mut Cluster),
    #[case] reason: &'static str,
) {
    let mut cluster = cluster();
    break_it(&mut cluster);

    let decoded = Cluster::decode(&cluster.encode().unwrap());

    assert_eq!(decoded, Err(MessageError::Invalid(reason)));
}

#[test]
fn decode____more_than_one_message____is_refused() {
    let mut bytes = cluster().encode().unwrap();
    bytes.push(0);

    assert_eq!(Cluster::decode(&bytes), Err(MessageError::Unreadable));
}

proptest! {
    #[test]
    fn decode____arbitrary_bytes____does_not_panic(bytes: Vec<u8>) {
        if let Ok(cluster) = Cluster::decode(&bytes) {
            let _ = cluster.primaries();
            for node in &cluster.nodes {
                let _ = cluster.presence(node);
            }
        }
    }
}
