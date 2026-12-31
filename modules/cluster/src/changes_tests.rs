#![allow(non_snake_case)]

use cluster_data::{Member, Node, Role, Standing};

use super::*;

/// The nodes 1 and 2 are a pair, and all is well.
fn cluster() -> Cluster {
    let members = [1, 2].map(|id| Member {
        id,
        is_witness: false,
        is_heard: true,
    });
    let node = |id: u32, name: &str, role: Role| Node {
        name: name.to_owned(),
        id: Some(id),
        address: String::new(),
        link: Link::Connected,
        problem: None,
        members: members.to_vec(),
        standing: Some(Standing {
            role,
            epoch: 1,
            partner: 3 - id,
            awaits_confirmation: false,
            behind: None,
            is_alone: false,
        }),
        apps: Vec::new(),
    };
    Cluster {
        nodes: vec![node(1, "a", Role::Primary), node(2, "b", Role::Standby)],
        ..Cluster::default()
    }
}

fn lose(cluster: &mut Cluster, index: usize) {
    cluster.nodes[index].link = Link::Lost {
        reason: String::new(),
        since: 0,
    };
}

fn set_role(cluster: &mut Cluster, index: usize, role: Role) {
    cluster.nodes[index].standing.as_mut().unwrap().role = role;
}

fn told(changes: &mut Changes, cluster: &Cluster) -> Vec<String> {
    let news = changes.of(cluster).into_iter();
    news.map(|(_, text)| text).collect()
}

const NONE: [String; 0] = [];

#[test]
fn of____all_is_well____nothing_is_said() {
    let mut changes = Changes::default();

    assert_eq!(told(&mut changes, &Cluster::default()), NONE);
    assert_eq!(told(&mut changes, &cluster()), NONE);
}

#[test]
fn of____node_is_gone_from_the_start____is_said_once() {
    let mut cluster = cluster();
    lose(&mut cluster, 1);
    cluster.nodes[0].members[1].is_heard = false;
    let mut changes = Changes::default();

    assert_eq!(told(&mut changes, &cluster), ["The node b is gone."]);
    assert_eq!(told(&mut changes, &cluster), NONE);
}

#[test]
fn of____handing_over____only_the_new_primary_is_news() {
    let mut cluster = cluster();
    let mut changes = Changes::default();
    changes.of(&cluster);

    set_role(&mut cluster, 0, Role::Down);
    let between = told(&mut changes, &cluster);
    set_role(&mut cluster, 1, Role::Primary);
    let after = told(&mut changes, &cluster);
    // The same one again is no news.
    set_role(&mut cluster, 1, Role::Down);
    changes.of(&cluster);
    set_role(&mut cluster, 1, Role::Primary);

    assert_eq!(between, NONE);
    assert_eq!(after, ["b is the primary now."]);
    assert_eq!(told(&mut changes, &cluster), NONE);
}

#[test]
fn of____two_primaries____is_said_until_there_is_one() {
    let mut cluster = cluster();
    let mut changes = Changes::default();
    changes.of(&cluster);

    set_role(&mut cluster, 1, Role::Primary);
    let two = told(&mut changes, &cluster);
    let again = told(&mut changes, &cluster);
    set_role(&mut cluster, 0, Role::Standby);

    assert_eq!(two, ["a and b both say that they are the primary."]);
    assert_eq!(again, NONE);
    assert_eq!(told(&mut changes, &cluster), ["b is the primary now."]);
}

#[test]
fn of____cut_off____is_over_with_the_first_connection() {
    let mut cluster = cluster();
    let mut changes = Changes::default();
    lose(&mut cluster, 0);
    lose(&mut cluster, 1);
    let cut_off = told(&mut changes, &cluster);
    assert_eq!(
        cut_off,
        ["There is no connection to any node of the cluster."]
    );
    assert_eq!(status(&cluster), "Cluster: no connection to a, b");

    cluster.nodes[1].link = Link::Connected;

    let back = told(&mut changes, &cluster);
    assert_eq!(back, ["There is a connection to the cluster again."]);
    assert_eq!(status(&cluster), "Cluster: no connection to a");
}
