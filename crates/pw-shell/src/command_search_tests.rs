#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn entries(titles: &[(&str, &str)]) -> Vec<Entry> {
    let entries = titles.iter().map(|(title, place)| Entry {
        title: (*title).to_owned(),
        place: (*place).to_owned(),
        action: Action::RunCommand((*title).to_owned()),
        shortcut: None,
    });
    entries.collect()
}

fn found<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a str> {
    let found = find(entries, query).into_iter();
    found.map(|entry| entry.title.as_str()).collect()
}

#[rstest]
#[case::nothing_typed("", &["Reopen", "Note list", "Open note", "Über"])]
#[case::only_spaces("  ", &["Reopen", "Note list", "Open note", "Über"])]
#[case::start_before_middle("open", &["Open note", "Reopen"])]
#[case::start_of_title_before_other_words("note", &["Note list", "Open note"])]
#[case::words_in_any_order("no op", &["Open note"])]
#[case::other_letters("ÜB", &["Über"])]
#[case::by_menu("view", &["Note list"])]
#[case::menu_and_title("file open", &["Open note", "Reopen"])]
#[case::one_word_is_missing("open sesame", &[])]
fn find____query____gives_the_best_first(#[case] query: &str, #[case] expected: &[&str]) {
    let entries = entries(&[
        ("Reopen", "File"),
        ("Note list", "View"),
        ("Open note", "File"),
        ("Über", "Help"),
    ]);

    assert_eq!(found(&entries, query), expected);
}

proptest! {
    #[test]
    fn find____any_texts____whole_title_is_found(title in "\\PC{0,20}", query in "\\PC{0,20}") {
        let entries = entries(&[(&title, "")]);

        let _ = find(&entries, &query);

        // Some letters change when they are made small a second time, or together with others.
        prop_assume!(title.to_lowercase().to_lowercase() == title.to_lowercase());
        prop_assert_eq!(find(&entries, &title).len(), 1);
    }
}
