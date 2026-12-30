#![allow(non_snake_case)]

use super::*;

fn run(command: &str) -> Action {
    Action::RunCommand(command.to_owned())
}

/// Titles, with the contents of menus in brackets.
fn outline(items: &[Item]) -> String {
    let titles = items.iter().map(|item| match &item.content {
        Content::Action(_) => item.title.clone(),
        Content::Menu(items) => format!("{}[{}]", item.title, outline(items)),
    });
    titles.collect::<Vec<_>>().join(" ")
}

#[test]
fn insert____paths_share_menus____are_merged() {
    let mut items = Vec::new();

    insert(&mut items, &["Edit", "Find"], run("a"));
    insert(&mut items, &["File", "New"], run("b"));
    insert(&mut items, &["Edit", "Text", "Bold"], run("c"));
    insert(&mut items, &["Edit", "Text", "Italic"], run("d"));

    assert_eq!(outline(&items), "Edit[Find Text[Bold Italic]] File[New]");
}

#[test]
fn insert____item_named_like_a_menu____keeps_both() {
    let mut items = Vec::new();

    insert(&mut items, &["Edit", "Find"], run("a"));
    insert(&mut items, &["Edit", "Find", "Next"], run("b"));

    assert_eq!(outline(&items), "Edit[Find Find[Next]]");
}
