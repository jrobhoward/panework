//! Dialogs that modules ask the shell for. The modules are instances of `crashy`, whose answer to the last call is
//! its saved state. The tests take the place of the shell's window and of the user.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;

use egui::Context;
use modshell_host::{Catalogue, DialogChoice, DialogContent, FileFilter, StateDir, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir};
use rstest::rstest;
use tempfile::TempDir;

/// A module with this ID that can use the shell's dialogs in this version.
fn manifest(id: &str, version: &str) -> String {
    let commands = ["ask", "open-file", "save-file", "call-dialogs", "panic"];
    let commands = commands.map(|c| format!(r#"{{ "id": "{id}.{c}", "title": "C" }}"#));
    format!(
        r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1,
            "requires": [{{ "service": "shell.dialogs", "version": "{version}" }}],
            "contributes": {{ "commands": [{}] }} }}"#,
        commands.join(",")
    )
}

struct Fixture {
    catalogue: Catalogue,
    state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    /// With the modules `one` and `two`.
    fn new(library: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new()
            .with_bundle("one", &manifest("one", "^1"), library.path())
            .with_bundle("two", &manifest("two", "^1.0"), library.path());
        let state = TempDir::new().unwrap();
        let dir = Some(StateDir::new(state.path()));
        Self {
            catalogue: Catalogue::scan(&Context::default(), modules.path(), Trust::Anyone, dir),
            state,
            _modules: modules,
        }
    }

    /// Runs commands, and then does what follows a frame.
    fn run(&self, commands: &[&str]) {
        for command in commands {
            self.catalogue.run_command(command).unwrap();
        }
        self.catalogue.deliver_changes();
    }

    /// The modules of the dialogs that are shown.
    fn asking(&self) -> Vec<String> {
        let dialogs = self.catalogue.dialogs();
        dialogs.iter().map(|dialog| dialog.module.clone()).collect()
    }

    /// Answers the first dialog, and does what follows a frame.
    fn choose(&self, choice: DialogChoice) {
        let id = self.catalogue.dialogs()[0].id;
        self.catalogue.answer_dialog(id, choice);
        self.catalogue.deliver_changes();
    }

    /// The last answer that a module got.
    fn answer(&self, module: &str) -> String {
        self.catalogue.save();
        let file = format!("module-{module}.state");
        fs::read_to_string(self.state.path().join(file)).unwrap()
    }
}

#[rstest]
#[case::egui_038(ModuleLibrary::build("crashy"))]
#[case::egui_035(ModuleLibrary::build_crashy_on_egui_035())]
fn dialogs____of_two_modules____are_answered_separately(#[case] library: ModuleLibrary) {
    let fixture = Fixture::new(&library);

    fixture.run(&["one.ask", "two.save-file"]);
    let shown = fixture.catalogue.dialogs();
    fixture.choose(DialogChoice::Button(0));

    assert_eq!(
        shown[0].content,
        DialogContent::Question {
            text: "What should the module do?".to_owned(),
            buttons: vec!["Go on".to_owned(), "Crash too".to_owned()],
        }
    );
    let save = DialogContent::SaveFile {
        // It suggested another directory.
        file_name: "a_b.txt".to_owned(),
        filters: Vec::new(),
    };
    assert_eq!(shown[1].content, save);
    assert_eq!(fixture.answer("one"), "the button Some(0)");
    assert_eq!(fixture.answer("two"), "requested");
    assert_eq!(fixture.asking(), ["two"]);
}

#[rstest]
#[case::chosen(DialogChoice::File("/a/é.txt".into()), "the file Some(\"/a/é.txt\")")]
#[case::closed(DialogChoice::Nothing, "the file None")]
#[case::not_shown(DialogChoice::NotShown("no desktop".to_owned()), "no answer: no desktop")]
fn open_file____each_choice____reaches_the_module(
    #[case] choice: DialogChoice,
    #[case] expected: &str,
) {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));

    fixture.run(&["one.open-file"]);
    let shown = fixture.catalogue.dialogs();
    fixture.choose(choice);

    let DialogContent::OpenFile { filters } = &shown[0].content else {
        panic!("{shown:?} should be about opening a file");
    };
    let [FileFilter { extensions, .. }] = &filters[..] else {
        panic!("{filters:?} should be one kind of files");
    };
    assert_eq!(extensions, &["txt", "md"]);
    assert_eq!(fixture.answer("one"), expected);
    assert_eq!(fixture.asking(), Vec::<String>::new());
}

#[test]
fn dialogs____module_fails____all_of_its_dialogs_vanish() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run(&["one.ask", "one.save-file", "one.ask", "two.ask"]);
    assert_eq!(fixture.asking(), ["one", "two"]);

    let id = fixture.catalogue.dialogs()[0].id;
    fixture.catalogue.run_command("one.panic").unwrap_err();
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.asking(), ["two"]);
    // The user was quick, or the system's dialog could not be closed.
    fixture.catalogue.answer_dialog(id, DialogChoice::Button(0));
    fixture.choose(DialogChoice::Button(0));
    assert_eq!(fixture.answer("two"), "the button Some(0)");
}

#[test]
fn dialogs____answer_makes_the_module_fail____the_next_one_vanishes() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run(&["one.ask", "one.save-file"]);

    fixture.choose(DialogChoice::Button(1));
    // The shell draws another frame after a failure.
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.asking(), Vec::<String>::new());
    let problems = fixture.catalogue.problems();
    assert!(
        problems[0]
            .message
            .contains("the second button was clicked")
    );
}

#[test]
fn call_service____only_answers_later____is_refused() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));

    fixture.run(&["one.call-dialogs"]);

    assert_eq!(fixture.answer("one"), "the other module failed");
    assert_eq!(fixture.asking(), Vec::<String>::new());
}

#[test]
fn scan____module_needs_a_newer_shell____says_so() {
    let library = ModuleLibrary::build("crashy");
    let manifest = manifest("one", "^1.7");
    let modules = ModulesDir::new().with_bundle("one", &manifest, library.path());

    let catalogue = Catalogue::scan(&Context::default(), modules.path(), Trust::Anyone, None);

    assert_eq!(catalogue.manifests().count(), 0);
    let expected = "it needs the service shell.dialogs in version ^1.7, but the shell has 1.0.0";
    assert_eq!(catalogue.problems()[0].message, expected);
}
