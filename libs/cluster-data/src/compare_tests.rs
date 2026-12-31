#![allow(non_snake_case)]

use super::*;
use crate::lib_tests::cluster;

/// The connection to a node is gone.
fn lose(cluster: &mut Cluster, index: usize) {
    cluster.nodes[index].link = Link::Lost {
        reason: "gone".to_owned(),
        since: 0,
    };
}

/// A node does not hear another one any more.
fn deafen(cluster: &mut Cluster, listener: usize, other: usize) {
    cluster.nodes[listener].members[other].is_heard = false;
}

fn names<'a>(nodes: &[&'a Node]) -> Vec<&'a str> {
    nodes.iter().map(|node| node.name.as_str()).collect()
}

#[test]
fn primaries____connection_to_it_is_lost____there_is_none() {
    let mut cluster = cluster();
    assert_eq!(names(&cluster.primaries()), ["alpha"]);

    lose(&mut cluster, 0);

    // What it said last is not what it is now.
    assert!(cluster.nodes[0].standing.is_some());
    assert!(cluster.primaries().is_empty());
}

#[test]
fn primaries____two_nodes____the_one_with_the_higher_epoch_is_first() {
    let mut cluster = cluster();
    let standing = cluster.nodes[1].standing.as_mut().unwrap();
    (standing.role, standing.epoch) = (Role::Primary, 5);

    assert_eq!(names(&cluster.primaries()), ["beta", "alpha"]);
}

#[test]
fn hears____each_way____is_what_that_node_says() {
    let mut cluster = cluster();
    deafen(&mut cluster, 0, 1);
    lose(&mut cluster, 2);
    let [alpha, beta, gamma] = &cluster.nodes[..] else {
        panic!("there are three nodes")
    };

    assert_eq!(cluster.hears(alpha, beta), Some(false));
    assert_eq!(cluster.hears(beta, alpha), Some(true));
    assert_eq!(cluster.hears(gamma, alpha), None);
    assert_eq!(cluster.hears(alpha, gamma), Some(true));
}

#[test]
fn hears____node_that_has_left____is_not_heard() {
    let mut cluster = cluster();
    cluster.nodes[0].members.remove(1);

    let heard = cluster.hears(&cluster.nodes[0], &cluster.nodes[1]);

    assert_eq!(heard, Some(false));
}

#[test]
fn presence____connection_lost____depends_on_what_the_others_say() {
    let mut cluster = cluster();
    let presence = |cluster: &Cluster| cluster.presence(&cluster.nodes[0]);
    assert_eq!(presence(&cluster), Presence::Here);

    lose(&mut cluster, 0);
    assert_eq!(presence(&cluster), Presence::OnlyHeard);
    deafen(&mut cluster, 1, 0);
    // The witness still hears it.
    assert_eq!(presence(&cluster), Presence::OnlyHeard);
    deafen(&mut cluster, 2, 0);
    assert_eq!(presence(&cluster), Presence::Gone);

    // Nobody is left who could say so.
    lose(&mut cluster, 1);
    lose(&mut cluster, 2);
    assert_eq!(presence(&cluster), Presence::Unknown);
}

#[test]
fn is_witness____each_node____only_the_third_one() {
    let cluster = cluster();

    let witnesses = cluster.nodes.iter().map(Node::is_witness);

    assert_eq!(witnesses.collect::<Vec<_>>(), [false, false, true]);
}
