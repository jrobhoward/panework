use super::*;

/// Without the module `notes`. `search` needs it.
fn without_notes() -> Choices {
    let mut choices = Choices::default();
    choices.off.insert("pw.notes".to_owned());
    choices
}

/// What is saved about the places of panels.
fn saved_places(window: &mut Window) -> serde_json::Value {
    window.shell.save();
    let state = window.shell.state.as_ref().unwrap();
    let layout = state.read(LAYOUT_FILE).unwrap().unwrap();
    let mut layout: serde_json::Value = serde_json::from_slice(&layout).unwrap();
    // The order of the modules that are there can be different.
    let mut known = layout["known"].take();
    let known = known.as_array_mut().unwrap();
    known.sort_by_key(ToString::to_string);
    layout["known"] = known.clone().into();
    layout
}

#[test]
fn restart____module_not_used_for_a_while____its_panels_are_where_they_were() {
    let dir = TempDir::new().unwrap();
    let modules = ModulesDir::new();
    let modules = ["crashy", "notes", "search"]
        .into_iter()
        .fold(modules, ModulesDir::with_module);
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");
    window.shell.open_tab("search.results".to_owned());
    window.shell.open_tab("crashy.main".to_owned());
    window.frame(vec![]);
    assert_eq!(window.shell.panels.title(FIRST), "first");
    let before = saved_places(&mut window);

    let mut without = window.restart_with(&without_notes());
    without.frame(vec![]);
    assert_eq!(without.tabs(), ["crashy.main"]);
    assert!(!without.shows("File/New") && !without.shows("Problems"));
    // A second start must not lose the places.
    let mut without = without.restart_with(&without_notes());
    without.frame(vec![]);
    let mut window = without.restart();
    window.frame(vec![]);

    assert_eq!(saved_places(&mut window), before);
    assert_eq!(window.shell.panels.title(FIRST), "first");
}

#[test]
fn reset_layout____module_not_used____its_copies_are_not_lost() {
    let dir = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.click(EDITOR);
    window.type_text("first");
    window.command("notes.open");
    window.shell.open_tab("search.results".to_owned());
    window.frame(vec![]);

    let mut without = window.restart_with(&without_notes());
    without.click_text("View");
    without.click_text("Reset layout");
    let mut window = without.restart();
    window.frame(vec![]);

    // The results of the search are open only if the user wants that.
    let mut tabs = window.tabs();
    tabs.sort_unstable();
    assert_eq!(tabs, ["notes.main", FIRST]);
}

/// With `notes` and `search`, which needs it, and the list of modules open.
fn window_with_list(state: &TempDir) -> Window {
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let mut window = Window::with_state(modules, Some(StateDir::new(state.path())));
    window.size = vec2(900.0, 900.0);
    window.click_text("Tools");
    window.click_text("Modules…");
    window.wait();
    window
}

/// The text of the checkbox for the module in the list.
fn entry(window: &mut Window, module_id: &str) -> String {
    let texts = window.texts();
    let mut texts = texts.into_iter().map(|(text, _)| text);
    let start = format!("{module_id} ");
    texts.find(|text| text.starts_with(&start)).unwrap()
}

#[test]
fn modules____turned_off_and_on____counts_from_the_next_start() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_list(&dir);
    assert!(window.shows("Loaded") && window.shows("On, but not loaded yet"));
    assert!(window.shows("Services: notes.store"));
    let notes = entry(&mut window, "pw.notes");

    window.click_text(&notes);
    // `search` needs it.
    assert!(window.shows("These need it, and would be off too: pw.search"));
    window.click_text("Turn off");
    assert!(window.shows("From the next start: off, since it needs pw.notes"));
    assert!(window.is_loaded("pw.notes"));
    let mut window = window.restart();
    window.frame(vec![]);

    assert!(window.tabs().is_empty() && !window.is_loaded("pw.notes"));
    assert!(!window.shows("Problems"));
    window.click_text("File");
    assert!(window.shows("Save") && !window.shows("Delete note"));
    window.key(Key::Escape, Modifiers::NONE);
    window.click_text("Tools");
    window.click_text("Modules…");
    window.wait();
    assert!(window.shows("Off, since it needs pw.notes"));
    window.click_text(&notes);
    assert!(window.shows("From the next start: on"));
    let mut window = window.restart();
    window.frame(vec![]);
    assert_eq!(window.tabs(), ["notes.main"]);
    assert!(window.is_loaded("pw.notes"));
}

#[test]
fn modules____user_cancels____nothing_changes() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_list(&dir);
    let notes = entry(&mut window, "pw.notes");

    window.click_text(&notes);
    window.click_text("Cancel");

    assert!(!window.shows("These need it") && !window.shows("From the next start"));
    let state = window.shell.state.as_ref().unwrap();
    assert_eq!(state.read(MODULES_FILE).unwrap(), None);
}

#[test]
fn modules____with_the_keyboard____can_be_turned_off() {
    let dir = TempDir::new().unwrap();
    let mut window = window_with_list(&dir);

    // From the title of this page over those of two others to the second module, which nobody needs.
    for _ in 0..4 {
        window.key(Key::Tab, Modifiers::NONE);
    }
    window.key(Key::Space, Modifiers::NONE);

    assert!(window.shows("From the next start: off"));
    let state = window.shell.state.clone().unwrap();
    let choices = module_choices(&state, &program());
    assert_eq!(choices.off.into_iter().collect::<Vec<_>>(), ["pw.search"]);
}

#[test]
fn modules____in_two_files____user_chooses_one() {
    let dir = TempDir::new().unwrap();
    let modules = ModulesDir::new().with_module("notes");
    fs::copy(modules.bundle("notes"), modules.bundle("older")).unwrap();
    let file = |name: &str| {
        let path = modules.bundle(name);
        path.file_name().unwrap().to_str().unwrap().to_owned()
    };
    let (first, second) = (file("notes"), file("older"));
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.size = vec2(900.0, 900.0);
    window.frame(vec![]);
    assert!(window.shows("Problems"));
    window.click_text("Tools");
    window.click_text("Modules…");
    window.wait();

    window.click_text("Use this file");
    assert!(window.shows(&format!("From the next start: not used, but {second}")));
    let mut window = window.restart();
    window.frame(vec![]);

    // The user has decided it, so it is no problem any more.
    assert!(!window.shows("Problems"));
    let catalogue = &window.shell.panels.catalogue;
    let usages: Vec<_> = catalogue.found().map(|(_, usage)| usage.clone()).collect();
    assert_eq!(usages, [Usage::OtherFile { file: second }, Usage::Used]);
    assert_eq!(catalogue.found().next().unwrap().0.file, first);
}

#[test]
fn start____choices_of_modules_unusable____uses_all_and_keeps_the_file() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join(MODULES_FILE), "damaged").unwrap();

    let modules = ModulesDir::new().with_module("notes");
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.frame(vec![]);

    assert_eq!(window.tabs(), ["notes.main"]);
    let files = fs::read_dir(dir.path()).unwrap();
    let mut names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    assert!(names.any(|name| name.starts_with("modules.json.unusable-")));
}

#[test]
fn modules____want_the_same_shortcut____user_chooses_who_gets_it() {
    let dir = TempDir::new().unwrap();
    let manifest = |id: &str| {
        format!(
            r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1,
                "contributes": {{ "commands": [
                    {{ "id": "{id}.run", "title": "Run {id}", "shortcut": "Mod+T" }}
                ] }} }}"#
        )
    };
    let modules = ["a", "b"].iter().fold(ModulesDir::new(), |modules, id| {
        modules.with_broken_library(id, &manifest(id))
    });
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.size = vec2(900.0, 900.0);
    let keys_of = |window: &Window, id: &str| {
        let action = Action::RunCommand(format!("{id}.run"));
        window.shell.shortcuts.text(&window.ctx, &action)
    };
    assert!(keys_of(&window, "a").is_some() && window.shows("Problems"));
    window.click_text("Tools");
    window.click_text("Modules…");
    window.wait();

    window.click_text("Run b (b.run)");

    // At once, and also after a restart.
    assert!(window.shows("A change counts when the program starts again."));
    for _ in 0..2 {
        window.frame(vec![]);
        assert_eq!(keys_of(&window, "a"), None);
        assert!(keys_of(&window, "b").is_some() && !window.shows("Problems"));
        window = window.restart();
    }
}

#[test]
fn module_choices____no_program_file____only_the_module_for_tests_is_off() {
    let dir = TempDir::new().unwrap();
    let state = StateDir::new(dir.path());

    let choices = module_choices(&state, &Program::default());

    assert_eq!(choices.off.into_iter().collect::<Vec<_>>(), ["pw.crashy"]);
}

#[test]
fn modules____long_list____question_and_result_are_in_view() {
    let dir = TempDir::new().unwrap();
    let manifest = |id: &str| {
        format!(r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1 }}"#)
    };
    let others = ["a", "b", "c", "d"];
    let modules = ModulesDir::new().with_module("notes").with_module("search");
    let modules = others.iter().fold(modules, |modules, id| {
        modules.with_broken_library(id, &manifest(id))
    });
    let mut window = Window::with_state(modules, Some(StateDir::new(dir.path())));
    window.click_text("Tools");
    window.click_text("Modules…");
    window.wait();

    // Over the titles of two pages and the other modules. The list scrolls only as far as the checkbox.
    for _ in 0..7 {
        window.key(Key::Tab, Modifiers::NONE);
        window.wait();
    }
    window.key(Key::Space, Modifiers::NONE);
    window.wait();
    assert!(window.shows("These need it") && window.shows("Turn off"));
    window.click_text("Turn off");
    window.wait();

    assert!(window.shows("From the next start: off"));
}
