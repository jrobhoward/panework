#![allow(non_snake_case)]

use egui::{Id, RawInput, TextEdit};
use pw_testing::key;
use rstest::rstest;

use super::*;
use crate::fonts;

/// A module with one command for each shortcut. The commands are `<module>.0`, `<module>.1` and so on.
fn module(id: &str, shortcuts: &[String]) -> ModuleManifest {
    let commands = shortcuts.iter().enumerate().map(|(index, keys)| {
        format!(r#"{{ "id": "{id}.{index}", "title": "T{index}", "shortcut": "{keys}" }}"#)
    });
    let json = format!(
        r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 2,
            "contributes": {{ "commands": [{}] }} }}"#,
        commands.collect::<Vec<_>>().join(",")
    );
    ModuleManifest::parse(json.as_bytes()).unwrap()
}

fn shortcuts(modules: &[ModuleManifest]) -> Shortcuts {
    Shortcuts::new(modules.iter(), &BTreeMap::new())
}

fn run(command_id: &str) -> Action {
    Action::RunCommand(command_id.to_owned())
}

/// Every shortcut that a manifest can have.
fn all() -> Vec<String> {
    let letters = ('A'..='Z').flat_map(|c| [format!("Mod+{c}"), format!("Mod+Shift+{c}")]);
    let digits = ('0'..='9').map(|c| format!("Mod+{c}"));
    let others =
        (1..=12).flat_map(|n| ["", "Mod+", "Shift+", "Mod+Shift+"].map(|m| format!("{m}F{n}")));
    letters.chain(digits).chain(others).collect()
}

/// The modifiers as `egui` gets them on Linux and Windows, and those on macOS.
fn on_each_system(modifiers: Modifiers) -> [Modifiers; 2] {
    let (mut other, mut mac) = (modifiers, modifiers);
    other.ctrl = modifiers.command;
    mac.mac_cmd = modifiers.command;
    [other, mac]
}

#[test]
fn take____several_events____takes_only_shortcuts() {
    let shortcuts = shortcuts(&[module("a", &["Mod+T".to_owned(), "F5".to_owned()])]);
    let typed = Event::Text("x".to_owned());
    let released = key(Key::T, false, Modifiers::COMMAND);
    let mut events = vec![
        key(Key::F5, true, Modifiers::NONE),
        typed.clone(),
        key(Key::T, true, Modifiers::COMMAND),
        released.clone(),
    ];

    let commands = shortcuts.take(&mut events, &[], &[]);

    assert_eq!(commands, [run("a.1"), run("a.0")]);
    assert_eq!(events, [typed, released]);
}

#[test]
fn take____held_down____is_taken_but_runs_nothing() {
    let shortcuts = shortcuts(&[module("a", &["Mod+T".to_owned()])]);
    let mut event = key(Key::T, true, Modifiers::COMMAND);
    if let Event::Key { repeat, .. } = &mut event {
        *repeat = true;
    }
    let mut events = vec![event];

    let commands = shortcuts.take(&mut events, &[], &[]);

    assert_eq!(commands, []);
    assert_eq!(events, []);
}

#[rstest]
#[case::with_shift(Modifiers::COMMAND | Modifiers::SHIFT)]
#[case::alt_gr(Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT)]
#[case::alone(Modifiers::NONE)]
#[case::ctrl_on_macos(Modifiers::CTRL)]
#[case::both_on_macos(Modifiers::CTRL | Modifiers::COMMAND | Modifiers::MAC_CMD)]
fn take____other_modifiers____leaves_the_key(#[case] modifiers: Modifiers) {
    let shortcuts = shortcuts(&[module("a", &["Mod+T".to_owned()])]);
    let mut events = vec![key(Key::T, true, modifiers)];

    let commands = shortcuts.take(&mut events, &[], &[]);

    assert_eq!(commands, []);
    assert_eq!(events.len(), 1);
}

#[rstest]
#[case::save(Key::S, Modifiers::COMMAND, Standard::Save)]
#[case::save_as(Key::S, Modifiers::COMMAND | Modifiers::SHIFT, Standard::SaveAs)]
#[case::undo(Key::Z, Modifiers::COMMAND, Standard::Undo)]
#[case::redo(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT, Standard::Redo)]
#[case::redo_on_windows(Key::Y, Modifiers::COMMAND, Standard::Redo)]
#[case::find(Key::F, Modifiers::COMMAND, Standard::Find)]
fn take____standard_command____only_if_the_panel_offers_it(
    #[case] pressed: Key,
    #[case] modifiers: Modifiers,
    #[case] standard: Standard,
) {
    let shortcuts = Shortcuts::default();
    let others: Vec<Standard> = Standard::ALL
        .into_iter()
        .filter(|s| *s != standard)
        .collect();
    let mut events = vec![key(pressed, true, modifiers)];

    assert_eq!(shortcuts.take(&mut events, &others, &[]), []);
    assert_eq!(events.len(), 1);
    let actions = shortcuts.take(&mut events, &[standard], &[]);

    assert_eq!(actions, [Action::Standard(standard)]);
    assert_eq!(events, []);
}

#[rstest]
#[case::menus(Key::F10, Modifiers::NONE, Action::OpenMenus)]
#[case::selection_menu(Key::F10, Modifiers::SHIFT, Action::OpenSelectionMenu)]
#[case::menu_key(Key::Menu, Modifiers::NONE, Action::OpenSelectionMenu)]
#[case::find_command(Key::P, Modifiers::COMMAND | Modifiers::SHIFT, Action::FindCommand)]
fn take____key_of_the_shell____is_taken_once(
    #[case] pressed: Key,
    #[case] modifiers: Modifiers,
    #[case] expected: Action,
) {
    let mut held = key(pressed, true, modifiers);
    if let Event::Key { repeat, .. } = &mut held {
        *repeat = true;
    }
    let mut events = vec![key(pressed, true, modifiers), held];

    let actions = Shortcuts::default().take(&mut events, &[], &[]);

    assert_eq!(actions, [expected]);
    assert_eq!(events, []);
}

#[test]
fn take____standard_command_held_down____only_undo_goes_on() {
    let held = |held| {
        let mut event = key(held, true, Modifiers::COMMAND);
        if let Event::Key { repeat, .. } = &mut event {
            *repeat = true;
        }
        event
    };
    let mut events = vec![held(Key::Z), held(Key::S)];

    let actions = Shortcuts::default().take(&mut events, &Standard::ALL, &[]);

    assert_eq!(actions, [Action::Standard(Standard::Undo)]);
    assert_eq!(events, []);
}

#[test]
fn take____panel_takes_keys____gets_them_and_no_others() {
    let shortcuts = shortcuts(&[module("a", &["Mod+G".to_owned()])]);
    let taken = ["Mod+F", "Mod+G"].map(|keys| Shortcut::try_from(keys.to_owned()).unwrap());
    let pressed = [Key::F, Key::G, Key::S];
    let mut events = pressed
        .map(|one| key(one, true, Modifiers::COMMAND))
        .to_vec();

    let actions = shortcuts.take(&mut events, &Standard::ALL, &taken);

    assert_eq!(actions, [Action::Standard(Standard::Save)]);
    assert_eq!(events.len(), 2);
}

#[test]
fn new____same_keys____first_one_keeps_them() {
    let keys = ["F5".to_owned(), "F5".to_owned(), "F4".to_owned()];
    let shortcuts = shortcuts(&[module("a", &keys), module("b", &keys[2..])]);
    let ctx = Context::default();

    let mut events = vec![
        key(Key::F5, true, Modifiers::NONE),
        key(Key::F4, true, Modifiers::NONE),
    ];
    let commands = shortcuts.take(&mut events, &[], &[]);

    assert_eq!(commands, [run("a.0"), run("a.2")]);
    assert_eq!(shortcuts.text(&ctx, &run("a.1")), None);
    let expected = [
        "The command \"T1\" (a.1) has no shortcut, since F5 belongs to \"T0\" (a.0).",
        "The command \"T0\" (b.0) has no shortcut, since F4 belongs to \"T2\" (a.2).",
    ];
    assert!(shortcuts.problems(&ctx).eq(expected));
}

#[test]
fn new____user_has_chosen____that_one_has_the_keys_and_it_is_no_problem() {
    let modules = ["a", "b", "c"].map(|id| module(id, &["Mod+T".to_owned()]));
    let ctx = Context::default();
    let chosen = |command: &str| {
        let chosen = BTreeMap::from([("Mod+T".to_owned(), command.to_owned())]);
        Shortcuts::new(modules.iter(), &chosen)
    };
    let order = |shortcuts: &Shortcuts| {
        let conflicts = shortcuts.conflicts();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].shortcut, "Mod+T");
        let ids = conflicts[0].commands.iter().map(|name| name.id.clone());
        ids.collect::<Vec<_>>()
    };

    let (second, gone) = (chosen("b.0"), chosen("gone.0"));

    assert!(second.text(&ctx, &run("b.0")).is_some());
    assert_eq!(second.text(&ctx, &run("a.0")), None);
    assert_eq!(order(&second), ["b.0", "a.0", "c.0"]);
    assert_eq!(second.problems(&ctx).count(), 0);
    // A command that is not there can't have them.
    assert!(gone.text(&ctx, &run("a.0")).is_some());
    assert_eq!(order(&gone), ["a.0", "b.0", "c.0"]);
    assert_eq!(gone.problems(&ctx).count(), 2);
}

#[test]
fn new____user_has_chosen_keys_of_the_shell____is_refused_all_the_same() {
    let chosen = BTreeMap::from([("F11".to_owned(), "a.0".to_owned())]);
    let modules = [module("a", &["F11".to_owned()])];

    let shortcuts = Shortcuts::new(modules.iter(), &chosen);

    assert!(shortcuts.entries.is_empty() && shortcuts.conflicts().is_empty());
    assert_eq!(shortcuts.problems(&Context::default()).count(), 1);
}

#[rstest]
#[case::copy("Mod+C", "text fields need")]
#[case::redo("Mod+Shift+Z", "text fields need")]
#[case::save("Mod+S", "belongs to File/Save")]
#[case::find("Mod+F", "belongs to Edit/Find")]
#[case::quit("Mod+Q", "the shell or the system needs")]
#[case::close("Mod+F4", "the shell or the system needs")]
#[case::full_screen("F11", "the shell or the system needs")]
#[case::next_panel("F6", "the shell or the system needs")]
#[case::previous_panel("Shift+F6", "the shell or the system needs")]
#[case::documentation("F1", "the shell or the system needs")]
#[case::menus("F10", "the shell or the system needs")]
#[case::context_menu("Shift+F10", "the shell or the system needs")]
#[case::find_command("Mod+Shift+P", "the shell or the system needs")]
#[case::usual_size("Mod+0", "the shell or the system needs")]
fn new____needed_elsewhere____is_refused(#[case] keys: &str, #[case] reason: &str) {
    let shortcuts = shortcuts(&[module("a", &[keys.to_owned()])]);

    let problems: Vec<String> = shortcuts.problems(&Context::default()).collect();

    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains(reason), "{}", problems[0]);
    assert!(shortcuts.entries.is_empty());
}

/// So that no shortcut takes a key from a text field. This asks the text field of egui itself.
#[test]
fn new____every_shortcut____those_that_are_left_do_nothing_in_a_text_field() {
    let shortcuts = shortcuts(&[module("a", &all())]);
    let ctx = Context::default();
    ctx.set_fonts(fonts::definitions());
    let id = Id::unique("text");
    // With something to undo and to redo, and the cursor in the middle.
    let mut text = String::new();
    let mut time = 0.0;
    let mut frame = |events: Vec<Event>| {
        // Long enough for a step that can be undone.
        time += 2.0;
        let input = RawInput {
            events,
            time: Some(time),
            focused: true,
            ..RawInput::default()
        };
        let mut cursor = None;
        let output = ctx.run_ui(input, |ui| {
            let field = TextEdit::multiline(&mut text).id(id).show(ui);
            field.response.request_focus();
            cursor = field.cursor_range;
        });
        output.drop_without_applying_deltas();
        (text.clone(), cursor)
    };
    let press = |pressed, modifiers| key(pressed, true, modifiers);
    frame(vec![]);
    for word in ["one ", "two\n", "three ", "four"] {
        frame(vec![Event::Text(word.to_owned())]);
        frame(vec![]);
    }
    frame(vec![press(Key::Z, Modifiers::COMMAND)]);
    frame(vec![press(Key::ArrowUp, Modifiers::NONE)]);
    let before = frame(vec![press(Key::ArrowLeft, Modifiers::NONE)]);
    assert!(before.0.len() > 4 && before.1.is_some(), "{before:?}");

    assert!(shortcuts.entries.len() > 60);
    for entry in &shortcuts.entries {
        for modifiers in on_each_system(entry.keys.modifiers) {
            let after = frame(vec![press(entry.keys.logical_key, modifiers)]);

            assert_eq!(after, before, "{:?}", entry.keys);
        }
    }
    // The test would notice.
    assert_ne!(
        frame(vec![press(Key::W, Modifiers::COMMAND | Modifiers::CTRL)]),
        before
    );
}
