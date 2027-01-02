#![allow(non_snake_case)]

use pw_host::FileFilter;

use super::*;

/// `crashy` under another ID. Its panel says which file it was to open.
const OPENS_FILES: &str = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2,
    "contributes": {
        "panels": [{ "id": "m.main", "title": "Main", "open": true }],
        "files": [{ "title": "Texts", "extensions": ["txt"] }, { "title": "Notes", "extensions": ["md"] }]
    } }"#;

fn modules() -> ModulesDir {
    ModulesDir::new().with_module_as("m", "crashy", OPENS_FILES)
}

/// Empty files with these names.
fn files(names: &[&str]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for name in names {
        fs::write(dir.path().join(name), "").unwrap();
    }
    dir
}

/// The user chooses a file in the dialog.
fn open(window: &mut Window, desktop: &Desktop, choice: DialogChoice) {
    window.key(Key::O, Modifiers::COMMAND);
    desktop.follow(window);
    desktop.choose(window, choice);
}

/// What the module did last, which it saves.
fn answer(window: &mut Window) -> String {
    window.shell.save();
    let state = window.shell.state.as_ref().unwrap().path();
    fs::read_to_string(state.join("module-m.state")).unwrap_or_default()
}

fn recent(window: &Window) -> Vec<String> {
    let paths = window.shell.files.recent.paths();
    let names = paths.map(|path| path.file_name().unwrap().to_string_lossy().into_owned());
    names.collect()
}

#[test]
fn open____by_menu____lets_a_module_open_the_chosen_file() {
    let (dir, state) = (files(&["a.txt"]), TempDir::new().unwrap());
    let state = Some(StateDir::new(state.path()));
    let (mut window, desktop) = (Window::with_state(modules(), state), Desktop::default());

    window.click_text("File");
    window.click_text("Open…");
    desktop.follow(&mut window);

    let filter = |name: &str, extensions: &[&str]| FileFilter {
        name: name.to_owned(),
        extensions: extensions.iter().map(|&one| one.to_owned()).collect(),
    };
    let filters = vec![
        filter("All of these", &["txt", "md"]),
        filter("Texts", &["txt"]),
        filter("Notes", &["md"]),
    ];
    assert_eq!(
        desktop.opened.borrow()[0].0,
        DialogContent::OpenFile { filters }
    );
    desktop.choose(&mut window, DialogChoice::File(dir.path().join("a.txt")));
    assert_eq!(answer(&mut window), "opened a.txt");
    assert!(window.shell.files.dialog.is_none());
}

#[test]
fn open____dialog_is_open_already____opens_no_second_one() {
    let (mut window, desktop) = (Window::new(modules()), Desktop::default());

    for _ in 0..2 {
        window.key(Key::O, Modifiers::COMMAND);
        desktop.follow(&mut window);
    }

    assert_eq!(desktop.opened.borrow().len(), 1);
}

#[test]
fn open____no_module_opens_files____is_not_in_the_menu() {
    let (mut window, desktop) = (
        Window::new(ModulesDir::new().with_module("notes")),
        Desktop::default(),
    );

    window.key(Key::O, Modifiers::COMMAND);
    desktop.follow(&mut window);
    window.click_text("File");

    assert!(desktop.opened.borrow().is_empty());
    assert!(window.shows("Save"));
    assert!(!window.shows("Open…"));
    assert!(!window.shows("Open recent"));
}

#[test]
fn open____module_opens_all_files____dialog_leaves_nothing_out() {
    let manifest = OPENS_FILES.replace("\"md\"", "\"*\"");
    let modules = ModulesDir::new().with_module_as("m", "crashy", &manifest);
    let (mut window, desktop) = (Window::new(modules), Desktop::default());

    window.key(Key::O, Modifiers::COMMAND);
    desktop.follow(&mut window);

    let filters = Vec::new();
    assert_eq!(
        desktop.opened.borrow()[0].0,
        DialogContent::OpenFile { filters }
    );
}

#[rstest]
#[case::refused("refused.txt", "refused.txt was not opened: refused on purpose.")]
#[case::other_kind(
    "a.rs",
    "a.rs was not opened: there is no module for files of this kind."
)]
fn open____not_possible____says_why(#[case] name: &str, #[case] expected: &str) {
    let dir = files(&[name]);
    let (mut window, desktop) = (Window::new(modules()), Desktop::default());

    open(
        &mut window,
        &desktop,
        DialogChoice::File(dir.path().join(name)),
    );

    assert!(window.shows(expected));
    // It is the shell that says so.
    assert!(!window.shows("From the module"));
    assert!(recent(&window).is_empty());
}

#[test]
fn open____no_dialog____says_why() {
    let (mut window, desktop) = (Window::new(modules()), Desktop::default());

    let reason = "there is no desktop".to_owned();
    open(&mut window, &desktop, DialogChoice::NotShown(reason));

    assert!(window.shows("No file can be chosen: there is no desktop."));
}

#[test]
fn recent____after_a_restart____opens_the_file_again() {
    let (dir, state) = (files(&["a.txt", "b.txt"]), TempDir::new().unwrap());
    let state = Some(StateDir::new(state.path()));
    let (mut window, desktop) = (Window::with_state(modules(), state), Desktop::default());
    for name in ["a.txt", "b.txt"] {
        let choice = DialogChoice::File(dir.path().join(name));
        open(&mut window, &desktop, choice);
    }

    let mut window = window.restart();
    assert_eq!(recent(&window), ["b.txt", "a.txt"]);
    for title in ["File", "Open recent"] {
        window.click_text(title);
    }
    window.click_text(&files::label(&dir.path().join("a.txt")));

    assert_eq!(answer(&mut window), "opened a.txt");
    assert_eq!(recent(&window), ["a.txt", "b.txt"]);
    window.run(&Action::ClearRecent);
    assert!(recent(&window.restart()).is_empty());
}

#[test]
fn recent____file_is_gone____is_taken_from_the_list() {
    let dir = files(&["refused.txt", "b.txt"]);
    let (mut window, desktop) = (Window::new(modules()), Desktop::default());
    let choice = DialogChoice::File(dir.path().join("b.txt"));
    open(&mut window, &desktop, choice);
    // As if it could be opened before.
    let refused = dir.path().join("refused.txt");
    window.shell.files.recent.add(&refused);

    window.run(&Action::OpenRecent(refused.clone()));
    assert_eq!(recent(&window), ["refused.txt", "b.txt"]);
    fs::remove_file(&refused).unwrap();
    window.run(&Action::OpenRecent(refused));

    assert_eq!(recent(&window), ["b.txt"]);
}

#[test]
fn recent____in_the_search_for_commands____is_found() {
    let dir = files(&["a.txt"]);
    let (mut window, desktop) = (Window::new(modules()), Desktop::default());
    let choice = DialogChoice::File(dir.path().join("a.txt"));
    open(&mut window, &desktop, choice);

    window.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
    window.frame(vec![]);
    window.type_text("a.txt");

    assert!(window.shows("Open recent"));
}
