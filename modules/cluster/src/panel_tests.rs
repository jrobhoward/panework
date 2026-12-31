//! The module as a whole, with nodes that the tests play.
#![allow(non_snake_case)]

use std::time::{Duration, Instant};

use cluster_data::{Link, Presence, Role};
use modshell_sdk::testing::Harness;
use rstest::rstest;
use serde_json::json;

use super::*;
use crate::test_node::{Command, Said, TestCluster, TestNode};

/// The module as the shell starts it, with settings from an earlier run. Nobody has opened a panel or used a service.
fn harness(cluster: &TestCluster) -> Harness<Module> {
    let state = json!({
        "version": 1, "settings": { "enabled": true, "contacts": cluster.contacts() }
    });
    let mut test = Harness::new(include_str!("../module.json"));
    test.restore(state.to_string().as_bytes()).unwrap();
    test
}

/// What another module gets to know.
fn state(test: &mut Harness<Module>) -> Cluster {
    let id = test.request(SERVICE, STATE, b"");
    Cluster::decode(&test.take_answer(id).unwrap().unwrap()).unwrap()
}

fn texts(test: &Harness<Module>) -> Vec<String> {
    let notices = test.notices().into_iter();
    notices.map(|notice| notice.text).collect()
}

/// Waits until all nodes are connected.
fn connected(test: &mut Harness<Module>) {
    test.wait_until(|test| {
        let nodes = state(test).nodes;
        !nodes.is_empty() && nodes.iter().all(|node| node.is_connected())
    });
}

fn node(test: &mut Harness<Module>, name: &str) -> cluster_data::Node {
    state(test).node(name).unwrap().clone()
}

fn is_lost(node: &cluster_data::Node) -> bool {
    matches!(node.link, Link::Lost { .. })
}

#[test]
fn start____settings_from_before____connects_to_all_without_being_used() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);

    // Only the nodes can tell, since a request would start the module too.
    test.wait_until(|_| {
        let is_followed = |node: &TestNode| {
            let requests = &node.say().requests;
            requests.iter().any(|line| line == "GET /v1/events")
        };
        cluster.nodes.iter().all(is_followed)
    });
    connected(&mut test);
    let state = state(&mut test);

    // The numbers follow from what the nodes say of each other.
    let ids: Vec<_> = state
        .nodes
        .iter()
        .map(|node| (node.name.as_str(), node.id))
        .collect();
    assert_eq!(
        ids,
        [("alpha", Some(1)), ("beta", Some(2)), ("gamma", Some(3))]
    );
    let roles: Vec<_> = state.nodes.iter().map(|node| node.role()).collect();
    assert_eq!(roles, [Some(Role::Primary), Some(Role::Standby), None]);
    assert!(state.nodes[2].is_witness() && state.nodes[2].problem.is_none());
    let standing = |index: usize| state.nodes[index].standing.as_ref().unwrap();
    assert_eq!((standing(0).behind, standing(1).behind), (Some(0), None));
    assert_eq!(state.nodes[0].apps[0].name, "ledger");
    // Everything is as it should be, so there is nothing to say.
    assert_eq!(texts(&test), Vec::<String>::new());
    assert_eq!(test.status(), None);
}

#[test]
fn watch____nothing_happens____nobody_is_told_anything() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);
    test.take_changes();
    let asked = cluster.nodes[0].say().requests.len();
    let start = Instant::now();

    // It goes on asking meanwhile.
    test.wait_until(|_| start.elapsed() > Duration::from_millis(2_500));

    assert!(cluster.nodes[0].say().requests.len() > asked);
    assert_eq!(test.take_changes(), Vec::<String>::new());
}

/// bulkhead has no event for it, for example after a node has become the primary.
#[test]
fn watch____app_starts_without_an_event____is_noticed() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);

    cluster.nodes[0].say().apps[0]["instances"] = json!(3);

    test.wait_until(|test| node(test, "alpha").apps[0].instances == 3);
    assert_eq!(state(&mut test).events, []);
}

#[test]
fn watch____same_event_again____is_kept_only_if_it_happened_twice() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);
    let alpha = &cluster.nodes[0];

    for session in [1, 2] {
        alpha.tell(&json!({ "kind": "member", "event": "down", "node": 2, "session": session }));
    }
    for _ in 0..2 {
        alpha.tell(
            &json!({ "kind": "instance", "event": "exit", "app": "ledger", "reason": "crashed" }),
        );
    }
    alpha.tell(&json!({ "kind": "member", "event": "down", "node": 2, "session": 3 }));
    test.wait_until(|test| state(test).events.len() >= 4);

    let events = state(&mut test).events.into_iter();
    let texts: Vec<_> = events.map(|event| event.text).collect();
    let (down, ended) = (
        "Counts beta as down",
        "An instance of ledger has ended: crashed",
    );
    assert_eq!(texts, [down, ended, ended, down]);
}

#[test]
fn watch____primary_fails____user_hears_of_it_and_of_the_new_one() {
    let mut cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);

    cluster.nodes[0].stop();
    test.wait_until(|test| is_lost(&node(test, "alpha")));
    // The others still hear it, so it could be only the way to it.
    let now = state(&mut test);
    let presence = now.presence(now.node("alpha").unwrap());
    assert_eq!(presence, Presence::OnlyHeard);
    assert_eq!(texts(&test), Vec::<String>::new());
    assert_eq!(
        test.status().as_deref(),
        Some("Cluster: no connection to alpha")
    );
    cluster.hear(1, false);
    cluster.promote(2, "down", 2);
    test.wait_until(|test| texts(test).len() >= 2);

    // It depends on the nodes which one comes first.
    let mut told = texts(&test);
    told.sort();
    assert_eq!(
        told,
        ["The node alpha is gone.", "beta is the primary now."]
    );
    // The events say the same in more detail. An answer of a node can be faster than its event.
    for (node, text) in [
        ("gamma", "Does not hear alpha any more"),
        ("beta", "Is the primary, in epoch 2"),
    ] {
        test.wait_until(|test| {
            let events = state(test).events;
            events
                .iter()
                .any(|event| event.node == node && event.text == text)
        });
    }

    test.close_notices();
    cluster.nodes[0].say().failover["role"] = json!("standby");
    cluster.nodes[0].start();
    cluster.hear(1, true);
    test.wait_until(|test| node(test, "alpha").role() == Some(Role::Standby));

    assert_eq!(texts(&test), ["The node alpha is back."]);
    assert_eq!(test.status(), None);
}

#[test]
fn watch____all_nodes_unreachable____is_said_once() {
    let mut cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);

    cluster.nodes.iter_mut().for_each(|node| node.stop());
    test.wait_until(|test| state(test).nodes.iter().all(is_lost));

    // Nobody knows whether they are gone.
    assert_eq!(
        texts(&test),
        ["There is no connection to any node of the cluster."]
    );
    assert_eq!(
        test.status().as_deref(),
        Some("Cluster: no connection to alpha, beta, gamma")
    );
}

#[test]
fn watch____wrong_key_for_one_node____the_others_are_connected() {
    let cluster = TestCluster::new();
    let other = cluster.nodes.len();
    assert_eq!(other, 3);
    let wrong = std::cell::RefCell::new(String::new());
    // That of beta, for alpha too.
    cluster.write_contacts(|name, key| {
        if name == "beta" {
            wrong.replace(key.to_string());
        }
        key.to_string()
    });
    cluster.write_contacts(|name, key| {
        if name == "alpha" {
            wrong.borrow().clone()
        } else {
            key.to_string()
        }
    });
    let mut test = harness(&cluster);

    test.wait_until(|test| {
        is_lost(&node(test, "alpha"))
            && node(test, "beta").is_connected()
            && node(test, "gamma").is_connected()
    });

    let Link::Lost { reason, .. } = &node(&mut test, "alpha").link else {
        panic!("it is not lost")
    };
    assert!(
        reason.starts_with("it can't be reached: ") && reason.contains("key"),
        "{reason}"
    );
    // It never got as far as a request.
    assert!(cluster.nodes[0].say().requests.is_empty());
}

#[rstest]
#[case::role(|said: &mut Said| said.failover["role"] = json!("queen"), "it has the unknown role \"queen\"")]
#[case::members(
    |said: &mut Said| said.members = json!({ "a": 1 }),
    "an answer of the node can't be read. It may have another version"
)]
fn watch____answer_that_makes_no_sense____is_a_problem_of_that_node(
    #[case] change: fn(&mut Said),
    #[case] problem: &str,
) {
    let cluster = TestCluster::new();
    change(&mut cluster.nodes[1].say());
    let mut test = harness(&cluster);

    connected(&mut test);

    assert_eq!(node(&mut test, "beta").problem.as_deref(), Some(problem));
    assert_eq!(node(&mut test, "beta").apps.len(), 1);
    assert_eq!(node(&mut test, "alpha").problem, None);
}

#[test]
fn watch____event_that_makes_no_sense____connects_again() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);

    cluster.nodes[0].tell_line("nonsense");
    test.wait_until(|test| is_lost(&node(test, "alpha")));

    let Link::Lost { reason, .. } = &node(&mut test, "alpha").link else {
        panic!("it is not lost")
    };
    assert_eq!(reason, "it has sent something that can't be read");
    connected(&mut test);
}

/// A computer that is suddenly off does not hang up.
#[test]
fn watch____node_says_nothing_any_more____counts_as_lost() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);

    cluster.nodes[0].say().is_stuck = true;
    test.wait_until(|test| is_lost(&node(test, "alpha")));

    let Link::Lost { reason, .. } = &node(&mut test, "alpha").link else {
        panic!("it is not lost")
    };
    assert_eq!(reason, "the node does not answer");
}

#[test]
fn watch____many_events____the_last_ones_are_kept() {
    let cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);

    for number in 0..MAX_EVENTS + 50 {
        cluster.nodes[0].tell(&json!({
            "kind": "instance", "event": "exit", "app": "ledger", "reason": format!("number {number}")
        }));
    }
    let last = format!(
        "An instance of ledger has ended: number {}",
        MAX_EVENTS + 49
    );
    test.wait_until(|test| {
        state(test)
            .events
            .last()
            .is_some_and(|event| event.text == last)
    });

    let state = state(&mut test);
    assert_eq!(state.events.len(), MAX_EVENTS);
    assert!(state.events[0].text.ends_with("number 50"));
    assert_eq!(state.events[0].time, 1_000);
    // It was not asked for the apps each time.
    let said = cluster.nodes[0].say();
    let asked = said
        .requests
        .iter()
        .filter(|line| *line == "GET /v1/apps")
        .count();
    assert!(asked < 20, "{asked}");
}

#[rstest]
#[case::accepted(Command::Accept, Ok("handing over"))]
#[case::refused(Command::Refuse, Err("this node is not the primary"))]
#[case::no_answer(Command::HangUp, Err("it can have happened or not"))]
fn switchover____told_once____caller_gets_the_answer(
    #[case] command: Command,
    #[case] expected: Result<&str, &str>,
) {
    let cluster = TestCluster::new();
    cluster.nodes[0].say().command = command;
    let mut test = harness(&cluster);
    connected(&mut test);

    let id = test.request(SERVICE, SWITCHOVER, b"alpha");
    let mut answer = None;
    test.wait_until(|test| {
        answer = answer.take().or_else(|| test.take_answer(id));
        answer.is_some()
    });

    match (answer.unwrap(), expected) {
        (Ok(answer), Ok(expected)) => assert_eq!(answer, expected.as_bytes()),
        (Err(error), Err(expected)) => assert!(error.to_string().ends_with(expected), "{error}"),
        (answer, _) => panic!("{answer:?}"),
    }
    let start = Instant::now();
    test.wait_until(|_| start.elapsed() > Duration::from_millis(300));
    assert_eq!(cluster.nodes[0].commands(), 1);
    assert_eq!(cluster.nodes[1].commands(), 0);
}

#[test]
fn switchover____no_connection_or_no_such_node____nothing_is_sent() {
    let mut cluster = TestCluster::new();
    let mut test = harness(&cluster);
    connected(&mut test);
    cluster.nodes[0].stop();
    test.wait_until(|test| is_lost(&node(test, "alpha")));

    let answers = ["alpha", "delta"].map(|name| {
        let id = test.request(SERVICE, SWITCHOVER, name.as_bytes());
        test.take_answer(id).unwrap().unwrap_err().to_string()
    });

    assert_eq!(
        answers,
        [
            "there is no connection to this node",
            "there is no such node"
        ]
    );
}

#[test]
fn page____contacts_chosen____connects_and_goes_on_the_next_time() {
    let cluster = TestCluster::new();
    let mut test = Harness::<Module>::new(include_str!("../module.json"));
    let state_before = state(&mut test);
    assert!(state_before.problem.unwrap().contains("names no cluster"));
    // Nobody has asked for a cluster, so that is no problem.
    assert_eq!(test.status(), None);

    let mut page = test.panel(PAGE);
    page.click("Watch a cluster of bulkhead");
    assert!(
        page.text()
            .contains("can also stop, replace and remove the apps")
    );
    page.click("Contacts");
    page.type_text(cluster.contacts().to_str().unwrap());
    page.click("Connect");
    connected(&mut test);

    assert_eq!(test.panel(PAGE).text().matches("\nConnected").count(), 3);
    let saved = test.save();
    let mut later = Harness::<Module>::new(include_str!("../module.json"));
    later.restore(&saved).unwrap();
    connected(&mut later);

    // It is turned off without another click.
    test.panel(PAGE).click("Watch a cluster of bulkhead");
    assert!(state(&mut test).nodes.is_empty());
}

#[test]
fn page____file_can_not_be_read____says_why_and_can_be_tried_again() {
    let cluster = TestCluster::new();
    let hidden = cluster.contacts().with_extension("hidden");
    std::fs::rename(cluster.contacts(), &hidden).unwrap();
    let mut test = harness(&cluster);

    let page = test.panel(PAGE);
    assert!(
        page.text().contains("contacts.toml can't be read: "),
        "{}",
        page.text()
    );
    let status = test.status().unwrap();
    assert!(
        status.starts_with("Cluster: ") && status.contains("can't be read"),
        "{status}"
    );

    std::fs::rename(&hidden, cluster.contacts()).unwrap();
    test.panel(PAGE).click("Connect");
    connected(&mut test);
    assert_eq!(test.status(), None);
}
