#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn tags(names: &[&str]) -> Vec<Tag> {
    let mut names = names.to_vec();
    names.sort_unstable();
    names.dedup();
    let tags = names.iter().map(|name| Tag {
        name: (*name).to_owned(),
        description: format!("about {}", name.len()),
        ..Tag::default()
    });
    tags.collect()
}

/// Titles, with the contents of folders in brackets.
fn outline(branches: &[Branch<'_>]) -> String {
    let titles = branches.iter().map(|branch| match branch {
        Branch::Folder {
            title, branches, ..
        } => format!("{title}[{}]", outline(branches)),
        Branch::Tag { title, .. } => (*title).to_owned(),
    });
    titles.collect::<Vec<_>>().join(" ")
}

fn count(branches: &[Branch<'_>]) -> usize {
    let counts = branches.iter().map(|branch| match branch {
        Branch::Folder { branches, .. } => count(branches),
        Branch::Tag { .. } => 1,
    });
    counts.sum()
}

#[rstest]
#[case::no_folders(&["b", "a"], "a b")]
#[case::folders(&["P/x", "P/y", "Q/x"], "P[x y] Q[x]")]
#[case::levels(&["P/A/x", "P/B/x", "P/z"], "P[A[x] B[x] z]")]
#[case::tag_named_like_a_folder(&["P", "P/x"], "P P[x]")]
#[case::folder_named_like_the_start_of_another(&["P/x", "P 2/x", "P2/x"], "P 2[x] P[x] P2[x]")]
#[case::empty_parts(&["/x", "P//x", "P/"], "[x] P[ [x]]")]
fn branches____names____are_grouped(#[case] names: &[&str], #[case] expected: &str) {
    let tags = tags(names);

    let branches = branches(&tags.iter().collect::<Vec<_>>());

    assert_eq!(outline(&branches), expected);
}

#[test]
fn branches____thousands_of_levels____are_cut_off() {
    let name = "a/".repeat(100_000);
    let tags = tags(&[&name]);

    let branches = branches(&tags.iter().collect::<Vec<_>>());

    assert_eq!(count(&branches), 1);
}

#[rstest]
#[case::everything("", &["Line/Pump/Speed", "Line/Tank/Level", "Weather"])]
#[case::words_in_any_order("LEVEL line", &["Line/Tank/Level"])]
#[case::description("about 7", &["Weather"])]
#[case::nothing("pump weather", &[])]
fn find____query____has_every_word(#[case] query: &str, #[case] expected: &[&str]) {
    let tags = tags(&["Weather", "Line/Tank/Level", "Line/Pump/Speed"]);

    let found: Vec<&str> = find(&tags, query).iter().map(|t| t.name.as_str()).collect();

    assert_eq!(found, expected);
}

#[test]
fn names____folder_and_tag_in_it____each_once_in_order() {
    let tags = tags(&["P/a", "P/b", "P2/a", "Q"]);
    let tags: Vec<&Tag> = tags.iter().collect();
    let nodes = [
        Node::Tag("Q".to_owned()),
        Node::Tag("P/b".to_owned()),
        Node::Folder("P".to_owned()),
        Node::Tag("gone".to_owned()),
    ];

    assert_eq!(names(&tags, &nodes), ["P/a", "P/b", "Q"]);
    assert_eq!(names(&tags, &[]), [""; 0]);
}

proptest! {
    #[test]
    fn branches____any_names____no_tag_is_lost(names in proptest::collection::vec("[a-c/é ]{0,8}", 0..30)) {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let tags = tags(&names);

        let branches = branches(&tags.iter().collect::<Vec<_>>());

        prop_assert_eq!(count(&branches), tags.len());
    }
}
