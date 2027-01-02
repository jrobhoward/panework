//! The panel, without the shell and without a cluster.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::rc::Rc;

use cluster_data::{Event, Link, Member, Message, Role, SERVICE, Standing};
use panework::ServiceError;
use panework::testing::{DialogChoice, DialogContent, Harness, TestPanel};
use rstest::rstest;

use super::*;
use panework::egui;

const PANEL: &str = "topology.main";

/// What the service says, and what it was told.
pub(crate) struct Service {
    pub(crate) cluster: Cluster,
    /// What it answers when it is told to switch over.
    pub(crate) answer: Result<(), &'static str>,
    pub(crate) told: Vec<String>,
}

/// `alpha` is the primary, `beta` the standby and `gamma` the witness.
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
        apps: Vec::new(),
    };
    let mut nodes = vec![
        node(1, "alpha", Some(Role::Primary)),
        node(2, "beta", Some(Role::Standby)),
        node(3, "gamma", None),
    ];
    let app = |name: &str, instances: u32| App {
        name: name.to_owned(),
        version: "1.2.0".to_owned(),
        status: "running".to_owned(),
        instances,
    };
    nodes[0].apps = vec![app("ledger", 2), app("meters", 1)];
    nodes[1].apps = vec![app("ledger", 0)];
    Cluster {
        nodes,
        ..Cluster::default()
    }
}

/// Makes `beta` the primary, in the next epoch.
fn promote_beta(cluster: &mut Cluster) {
    for (index, role) in [(0, Role::Standby), (1, Role::Primary)] {
        let standing = cluster.nodes[index].standing.as_mut().unwrap();
        (standing.role, standing.epoch) = (role, 5);
    }
}

fn lose(cluster: &mut Cluster, index: usize) {
    cluster.nodes[index].link = Link::Lost {
        reason: "the node does not answer".to_owned(),
        since: 61_000,
    };
}

fn harness(cluster: Cluster) -> (Harness<Topology>, Rc<RefCell<Service>>) {
    let module = Topology {
        zone: TimeZone::UTC,
        ..Topology::default()
    };
    let mut test = Harness::with_module(module, include_str!("../module.json"));
    let service = Rc::new(RefCell::new(Service {
        cluster,
        answer: Ok(()),
        told: Vec::new(),
    }));
    let shared = Rc::clone(&service);
    test.serve(SERVICE, move |method, request| {
        let mut service = shared.borrow_mut();
        if method == STATE.name() {
            return Ok(service.cluster.encode().unwrap());
        }
        assert_eq!(method, SWITCHOVER.name());
        service
            .told
            .push(String::from_utf8(request.to_vec()).unwrap());
        let answer = service.answer.map(|()| b"handing over".to_vec());
        answer.map_err(ServiceError::new)
    });
    (test, service)
}

/// Changes what the service says, and tells the module about it.
fn change(
    test: &mut Harness<Topology>,
    service: &RefCell<Service>,
    change: impl FnOnce(&mut Cluster),
) {
    change(&mut service.borrow_mut().cluster);
    test.service_changed(SERVICE);
}

/// All of the texts are shown.
fn assert_shows(panel: &TestPanel<'_, Topology>, texts: &[&str]) {
    for text in texts {
        assert!(panel.shows(text), "{text} is missing in:\n{}", panel.text());
    }
}

#[test]
fn panel____all_is_well____shows_the_nodes_and_their_apps() {
    let (mut test, _) = harness(cluster());

    let panel = test.panel(PANEL);

    assert_shows(
        &panel,
        &[
            "alpha is the primary.",
            "Primary",
            "Standby",
            "Witness",
            "Epoch 4, 2 apps",
            "Epoch 4, 1 app",
            "Has all replicated data",
            "Decides between the others",
            "1.2.0, running, 2 instances",
            "1.2.0, running, 1 instance",
            "1.2.0, running",
            "–",
            "Nothing has happened since the connection.",
        ],
    );
    assert_eq!(panel.text().matches("Connected").count(), 3);
    assert!(!panel.text().contains("does not hear"));
}

#[test]
fn panel____connection_is_lost____shows_no_old_values_as_current() {
    let (mut test, service) = harness(cluster());
    test.panel(PANEL);

    change(&mut test, &service, |cluster| lose(cluster, 0));

    let panel = test.panel(PANEL);
    assert_shows(
        &panel,
        &[
            "No node says that it is the primary.",
            "was the primary",
            "No connection since",
            "1970-01-01 00:01:01",
            "alpha: no connection, the node does not answer. Other nodes still hear it.",
        ],
    );
    // Its apps and its epoch can be different by now.
    assert!(!panel.shows("meters") && !panel.shows("Epoch 4, 2 apps"));
    // Only the primary knows how far the standby is.
    assert!(!panel.shows("Has all replicated data"));
}

#[test]
fn panel____node_is_gone_for_all____one_line_says_so() {
    let mut cluster = cluster();
    lose(&mut cluster, 2);
    cluster.nodes[0].members[2].is_heard = false;
    cluster.nodes[1].members[2].is_heard = false;
    let (mut test, _) = harness(cluster);

    let mut panel = test.panel(PANEL);

    let line =
        "gamma: no connection, the node does not answer. The other nodes do not hear it either.";
    assert_shows(&panel, &[line]);
    assert!(!panel.text().contains("does not hear"));
    // The list begins below all boxes.
    panel.resize(egui::vec2(900.0, 700.0));
    let lowest_box = panel.widget("gamma").rect.bottom();
    assert!(panel.widget(line).rect.top() > lowest_box + 50.0);
}

#[test]
fn panel____nodes_disagree____says_who_does_not_hear_whom() {
    let mut cluster = cluster();
    cluster.nodes[1].members[0].is_heard = false;
    promote_beta(&mut cluster);
    cluster.nodes[0].standing.as_mut().unwrap().role = Role::Primary;
    cluster.nodes[0].standing.as_mut().unwrap().epoch = 4;
    let (mut test, _) = harness(cluster);

    let mut panel = test.panel(PANEL);

    assert_shows(
        &panel,
        &[
            "beta and alpha both say that they are the primary. beta has the higher epoch.",
            "beta does not hear alpha.",
        ],
    );
    assert!(!panel.shows("alpha does not hear beta."));
    // It is not clear which one should hand over.
    panel.click("Switch over…");
    assert!(test.dialog().is_none());
}

#[rstest]
#[case::behind(|standing: &mut Standing| standing.behind = Some(12), 0, "12 entries behind")]
#[case::one(|standing: &mut Standing| standing.behind = Some(1), 0, "1 entry behind")]
#[case::alone(|standing: &mut Standing| standing.is_alone = true, 0, "New data is only here")]
#[case::waits(
    |standing: &mut Standing| standing.awaits_confirmation = true,
    1,
    "Waits for a confirmation to take over"
)]
fn panel____pair____says_how_the_data_is(
    #[case] change: fn(&mut Standing),
    #[case] index: usize,
    #[case] expected: &str,
) {
    let mut cluster = cluster();
    change(cluster.nodes[index].standing.as_mut().unwrap());
    let (mut test, _) = harness(cluster);

    assert_shows(&test.panel(PANEL), &[expected]);
}

#[test]
fn panel____no_cluster____says_why() {
    let problem = Some("the settings name no cluster".to_owned());
    let (mut test, service) = harness(Cluster {
        problem,
        ..Cluster::default()
    });
    assert_shows(&test.panel(PANEL), &["the settings name no cluster."]);

    change(&mut test, &service, |now| *now = cluster());

    assert_shows(&test.panel(PANEL), &["alpha is the primary."]);
}

#[test]
fn panel____events____last_one_is_at_the_top() {
    let mut cluster = cluster();
    cluster.events = (1..=3)
        .map(|number| Event {
            time: number * 1_000,
            node: "alpha".to_owned(),
            text: format!("Event {number}"),
        })
        .collect();
    let (mut test, _) = harness(cluster);

    let text = test.panel(PANEL).text();

    let places = ["Event 3", "Event 2", "Event 1"].map(|event| text.find(event).unwrap());
    assert!(places.is_sorted(), "{text}");
    assert!(text.contains("1970-01-01 00:00:03"));
}

#[test]
fn panel____nothing_changes____is_not_drawn_again() {
    let (mut test, service) = harness(cluster());
    test.panel(PANEL).check_current();
    let frames = test.panel(PANEL).frames();

    assert_eq!(test.panel(PANEL).frames(), frames);

    change(&mut test, &service, |cluster| lose(cluster, 2));
    assert!(test.panel(PANEL).frames() > frames);
}

#[test]
fn switch_over____confirmed____is_under_way_until_there_is_a_new_primary() {
    let (mut test, service) = harness(cluster());

    test.panel(PANEL).click("Switch over…");
    let dialog = test.dialog().unwrap();
    let DialogContent::Question { text, .. } = &dialog.content else {
        panic!("{dialog:?}")
    };
    assert_eq!(dialog.title, "Hand over from alpha to beta?");
    assert!(text.ends_with("beta has all replicated data."), "{text}");
    assert!(service.borrow().told.is_empty());
    test.answer_dialog(DialogChoice::Button(0));

    assert_eq!(service.borrow().told, ["alpha"]);
    let under_way = "alpha hands over. beta is not the primary yet.";
    assert_shows(&test.panel(PANEL), &[under_way]);
    // The first node lets go before the other one takes over.
    change(&mut test, &service, |cluster| {
        cluster.nodes[0].standing.as_mut().unwrap().role = Role::Down;
    });
    assert_shows(&test.panel(PANEL), &[under_way]);
    change(&mut test, &service, promote_beta);
    let panel = test.panel(PANEL);
    assert_shows(&panel, &["beta is the primary."]);
    assert!(!panel.shows(under_way));
}

#[rstest]
#[case::cancel(DialogChoice::Button(1))]
#[case::closed(DialogChoice::Nothing)]
fn switch_over____not_confirmed____nothing_is_sent(#[case] choice: DialogChoice) {
    let (mut test, service) = harness(cluster());
    test.panel(PANEL).click("Switch over…");

    test.answer_dialog(choice);

    assert!(service.borrow().told.is_empty());
    // It can be tried again.
    test.panel(PANEL).click("Switch over…");
    assert!(test.dialog().is_some());
}

#[test]
fn switch_over____refused____says_why_until_it_worked() {
    let (mut test, service) = harness(cluster());
    service.borrow_mut().answer = Err("it can have happened or not");
    test.panel(PANEL).click("Switch over…");

    test.answer_dialog(DialogChoice::Button(0));

    let reason = "Telling alpha to hand over: it can have happened or not.";
    assert_shows(&test.panel(PANEL), &[reason]);
    assert_eq!(service.borrow().told, ["alpha"]);
    change(&mut test, &service, promote_beta);
    assert!(!test.panel(PANEL).shows(reason));
}

#[test]
fn switch_over____from_the_menu____asks_the_same() {
    let (mut test, service) = harness(cluster());
    test.panel(PANEL);

    test.command(SWITCH_OVER);
    // A second one while the user has not answered.
    test.command(SWITCH_OVER);
    test.answer_dialog(DialogChoice::Button(1));

    assert!(test.dialog().is_none());
    assert!(service.borrow().told.is_empty());
}

#[test]
fn switch_over____from_the_menu_without_a_primary____says_why() {
    let mut without = cluster();
    without.nodes[0].standing.as_mut().unwrap().role = Role::Down;
    let (mut test, service) = harness(without);
    test.panel(PANEL);

    test.command(SWITCH_OVER);

    assert!(test.dialog().is_none());
    let text = test.panel(PANEL).text();
    assert_eq!(
        text.matches("No node says that it is the primary.").count(),
        2
    );
    // It is out of date once there is one.
    change(&mut test, &service, |now| *now = cluster());
    assert!(!test.panel(PANEL).text().contains("No node says"));
}
