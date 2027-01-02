#![allow(non_snake_case)]

use egui::{Context, RawInput, pos2};
use pw_testing::{ModulesDir, click};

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
        "File[Save Save as… Close - Exit] Edit[Undo Redo - Cut Copy Paste Select all - Find -] View[Minimize Layouts[Manage layouts…] Reset layout - Larger Smaller Normal size - Full screen] Tools[Modules… Options…] Help[Documentation Keyboard shortcuts Find command… - About]"
    );
}

#[test]
fn new____modules_add_new_things____are_together_at_the_top() {
    let module = |id: &str, path: &str| {
        format!(
            r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 2,
                "contributes": {{ "commands": [{{ "id": "{id}.new", "title": "New" }}],
                    "menus": [{{ "path": "File/Print {id}", "command": "{id}.new" }},
                        {{ "path": "{path}", "command": "{id}.new" }}] }} }}"#
        )
    };
    let modules = ModulesDir::new()
        .with_broken_library("a", &module("a", "File/New/Note"))
        .with_broken_library("b", &module("b", "File/New/Chart"));
    let catalogue = Catalogue::scan(
        &Context::default(),
        modules.path(),
        pw_host::Trust::Anyone,
        None,
    );

    let menus = Menus::new(&catalogue);

    let outline = outline(&menus.items);
    let expected = "File[New[Note Chart] - Save Save as… Close - Print a Print b - ";
    assert!(outline.starts_with(expected), "{outline}");
}

#[test]
fn set_recent____module_opens_files____has_them_below_open() {
    let manifest = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 2,
        "contributes": { "files": [{ "title": "Text", "extensions": ["txt"] }] } }"#;
    let modules = ModulesDir::new().with_broken_library("a", manifest);
    let trust = pw_host::Trust::Anyone;
    let catalogue = Catalogue::scan(&Context::default(), modules.path(), trust, None);
    let mut menus = Menus::new(&catalogue);

    for files in [&["/a", "/b"][..], &["/c"]] {
        menus.set_recent(files.iter().map(Path::new));
    }

    let outline_with = outline(&menus.items);
    let expected = "File[Open… Open recent[/c - Clear list] - Save Save as… Close - Exit]";
    assert!(outline_with.starts_with(expected), "{outline_with}");
    menus.set_recent(std::iter::empty());
    assert!(outline(&menus.items).contains("Open recent[Clear list] -"));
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
    let expected = "View[Minimize Layouts[Day Week - Manage layouts…] Reset layout -";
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
