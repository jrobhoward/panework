use egui::OutputCommand;

use super::*;

/// A module that only brings a text. Its library is not one.
const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "a", "version": "1.0.0", "abi": 1,
    "contributes": { "docs": [{ "title": "About A", "file": "a.md" }] } }"#;

fn with_text(text: &str) -> ModulesDir {
    let modules = ModulesDir::new();
    let (library, file) = (modules.path().join("library"), modules.path().join("text"));
    fs::write(&library, "not a library").unwrap();
    fs::write(&file, text).unwrap();
    let builder = bundle_builder("a", MANIFEST, &library);
    let builder = builder.add_schema_file(&file, "a.md").unwrap();
    builder.write(modules.bundle("a")).unwrap();
    modules
}

/// With the documentation open at the text of the module.
fn window_with_text(modules: ModulesDir) -> Window {
    let mut window = Window::new(modules);
    window.frame(vec![]);
    window.key(Key::F1, Modifiers::NONE);
    window.wait();
    window.click_text("About A");
    window.wait();
    window
}

#[test]
fn documentation____from_the_menu____lists_texts_and_loads_no_module() {
    let modules = ModulesDir::new().with_module("trend").with_module("source");
    let mut window = Window::new(modules);

    window.click_text("Help");
    window.click_text("Documentation");
    window.wait();
    assert!(window.shows("The window") && window.shows("Layouts"));
    window.click_text("Charts");
    window.wait();

    assert!(window.shows("Choose the time"));
    assert!(!window.is_loaded("pw.trend") && !window.is_loaded("pw.source"));
}

#[test]
fn documentation____closed_with_escape____typing_goes_on_in_the_panel() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.click(EDITOR);
    window.type_text("a");

    window.key(Key::F1, Modifiers::NONE);
    window.wait();
    assert!(window.shows("Documentation") && window.focused().is_empty());
    // It is not a tab.
    window.key(Key::F4, Modifiers::COMMAND);
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();
    window.type_text("b");

    assert!(!window.shows("Documentation"));
    assert_eq!(window.tabs(), ["notes.main"]);
    assert_eq!(window.text().as_deref(), Some("ab"));
}

#[test]
fn documentation____user_works_in_a_panel____stays_open_and_f6_leads_back() {
    let mut window = Window::new(ModulesDir::new().with_module("notes"));
    window.size = vec2(1200.0, 600.0);
    window.click(EDITOR);
    window.key(Key::F1, Modifiers::NONE);
    window.wait();

    window.key(Key::F6, Modifiers::SHIFT);
    window.wait();
    assert_eq!(window.focused(), ["notes.main"]);
    window.type_text("a");
    assert_eq!(window.text().as_deref(), Some("a"));
    window.key(Key::Escape, Modifiers::NONE);
    window.wait();
    assert!(window.shows("The window"));
    window.key(Key::F6, Modifiers::NONE);
    window.wait();

    assert!(window.focused().is_empty() && window.shell.documentation.has_focus());
}

#[test]
fn documentation____page_down____moves_the_text() {
    let lines: String = (0..200).map(|line| format!("- line {line}\n")).collect();
    let mut window = window_with_text(with_text(&lines));
    assert!(window.shows("line 1") && !window.shows("line 60"));
    // Also after a click into the text.
    window.click_text("line 2");
    window.wait();

    for _ in 0..3 {
        window.key(Key::PageDown, Modifiers::NONE);
    }
    window.wait();

    assert!(window.shows("line 60"));
    for _ in 0..3 {
        window.key(Key::PageUp, Modifiers::NONE);
    }
    window.wait();
    assert!(window.shows("line 1") && !window.shows("line 60"));
}

#[rstest]
#[case::web("https://example.com/a", true)]
#[case::file("file:///etc/passwd", false)]
#[case::other_text("b.md", false)]
fn documentation____link_clicked____opens_only_web_pages(#[case] link: &str, #[case] opens: bool) {
    let mut window = window_with_text(with_text(&format!("[the link]({link})")));
    let place = window.place("the link");

    let mut opened = Vec::new();
    for events in click(place) {
        let output = window.frame(vec![events]);
        for command in &output.platform_output.commands {
            if let OutputCommand::OpenUrl(link) = command {
                opened.push(link.url.clone());
            }
        }
    }

    let expected: &[&str] = if opens { &[link] } else { &[] };
    assert_eq!(opened, expected);
}

#[test]
fn documentation____text_is_missing____says_so_in_the_window() {
    let modules = ModulesDir::new().with_broken_library("a", MANIFEST);

    let mut window = window_with_text(modules);

    assert!(window.shows("could not read a.md of the module a: it has no a.md"));
    window.click_text("The window");
    window.wait();
    assert!(window.shows("Layouts"));
}
