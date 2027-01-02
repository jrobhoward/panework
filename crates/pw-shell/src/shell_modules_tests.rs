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
