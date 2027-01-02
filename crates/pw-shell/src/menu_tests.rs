#![allow(non_snake_case)]

use egui::{Context, RawInput, pos2};
use pw_testing::click;

use super::*;
use crate::fonts;

fn run(command: &str) -> Action {
    Action::RunCommand(command.to_owned())
}

/// Titles, with the contents of menus in brackets.
fn outline(items: &[Item]) -> String {
    let titles = items.iter().map(|item| match &item.content {
        Content::Action(_) => item.title.clone(),
        Content::Menu(items) => format!("{}[{}]", item.title, outline(items)),
        Content::Separator => "-".to_owned(),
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

#[test]
fn new____no_modules____has_the_items_of_the_shell() {
    let dir = tempfile::TempDir::new().unwrap();
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, dir.path(), pw_host::Trust::Anyone, None);

    let menus = Menus::new(&catalogue);

    let exit = if cfg!(target_os = "macos") {
        "Quit"
    } else {
        "Exit"
    };
    assert_eq!(
        outline(&menus.items).replace(exit, "Exit"),
        "File[Save Close - Exit] Edit[Undo Redo - Cut Copy Paste Select all - Find -] View[Minimize Layouts[Manage layouts…] Reset layout] Tools[Options…] Help[Find command… - About]"
    );
}

#[test]
fn set_layouts____twice____lists_the_last_ones() {
    let dir = tempfile::TempDir::new().unwrap();
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, dir.path(), pw_host::Trust::Anyone, None);
    let mut menus = Menus::new(&catalogue);
    menus.set_layouts(["Night", "Day"].into_iter());

    menus.set_layouts(["Day", "Week"].into_iter());

    let outline = outline(&menus.items);
    let expected = "View[Minimize Layouts[Day Week - Manage layouts…] Reset layout]";
    assert!(outline.contains(expected), "{outline}");
}

/// Opens the only menu, clicks its only item, and returns what was chosen.
fn choose(can_run: bool) -> Option<Action> {
    let mut items = Vec::new();
    insert(&mut items, &["File", "Delete note"], run("a"));
    let mut menus = Menus {
        items,
        bar: Bar::default(),
    };
    let ctx = Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut chosen = None;
    let mut frame = |events| {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            let action = menus.show(ui, &[], &Shortcuts::default(), &|_| can_run);
            chosen = chosen.take().or(action.chosen);
        });
        output.drop_without_applying_deltas();
    };
    frame(vec![]);
    for pos in [pos2(15.0, 10.0), pos2(30.0, 38.0)] {
        for event in click(pos) {
            frame(vec![event]);
        }
        frame(vec![]);
    }
    chosen
}

#[test]
fn show____command_can_not_run____item_is_disabled() {
    assert_eq!(choose(true), Some(run("a")));
    assert_eq!(choose(false), None);
}
