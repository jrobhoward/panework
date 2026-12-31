#![allow(non_snake_case)]

use rstest::rstest;

use super::*;
use crate::panel_tests::cluster;

#[rstest]
#[case(None, "until then.")]
#[case(Some(0), "beta has all replicated data.")]
#[case(Some(1), "beta still lacks 1 entry of the replicated data.")]
#[case(Some(40), "beta still lacks 40 entries of the replicated data.")]
fn question____replicated_data____says_what_is_missing(
    #[case] behind: Option<u64>,
    #[case] expected: &str,
) {
    let mut cluster = cluster();
    cluster.nodes[0].standing.as_mut().unwrap().behind = behind;

    let question = Plan::new(&cluster).unwrap().question();

    assert!(question.ends_with(expected), "{question}");
}

#[test]
fn new____partner_is_not_listed____is_named_by_its_number() {
    let mut cluster = cluster();
    cluster.nodes.remove(1);

    let plan = Plan::new(&cluster).unwrap();

    assert_eq!((plan.from.as_str(), plan.to.as_str()), ("alpha", "node 2"));
}

#[test]
fn follow____same_primary_in_the_same_epoch____is_still_under_way() {
    let mut cluster = cluster();
    let mut handover = Handover::UnderWay(Plan::new(&cluster).unwrap());

    handover.follow(&cluster);
    assert!(matches!(handover, Handover::UnderWay(_)));
    // The old one can be the primary again, if the other one was not able to take over.
    cluster.nodes[0].standing.as_mut().unwrap().epoch += 1;
    handover.follow(&cluster);

    assert_eq!(handover, Handover::None);
}
