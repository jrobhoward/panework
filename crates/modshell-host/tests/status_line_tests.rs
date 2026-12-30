//! The status line, tasks and notifications of modules. The modules are instances of `crashy`, whose answer to the last
//! call is its saved state. The tests take the place of the shell's window and of the user.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use egui::Context;
use modshell_host::{Catalogue, NoticeLevel, StateDir, Trust};
use modshell_testing::{ModuleLibrary, ModulesDir};
use rstest::rstest;
use tempfile::TempDir;

fn manifest(id: &str) -> String {
    let commands = [
        "work",
        "start-task",
        "start-fixed-task",
        "step-task",
        "end-task",
        "status",
        "clear-status",
        "notify",
        "warn",
        "panic",
    ];
    let commands = commands.map(|c| format!(r#"{{ "id": "{id}.{c}", "title": "C" }}"#));
    format!(
        r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1,
            "requires": [{{ "service": "shell.status", "version": "^1" }}],
            "contributes": {{ "commands": [{}] }} }}"#,
        commands.join(",")
    )
}

struct Fixture {
    ctx: Context,
    catalogue: Catalogue,
    state: TempDir,
    _modules: ModulesDir,
}

impl Fixture {
    /// With the modules `one` and `two`.
    fn new(library: &ModuleLibrary) -> Self {
        let modules = ModulesDir::new()
            .with_bundle("one", &manifest("one"), library.path())
            .with_bundle("two", &manifest("two"), library.path());
        let state = TempDir::new().unwrap();
        let ctx = Context::default();
        let dir = Some(StateDir::new(state.path()));
        Self {
            catalogue: Catalogue::scan(&ctx, modules.path(), Trust::Anyone, dir),
            ctx,
            state,
            _modules: modules,
        }
    }

    /// Runs commands in one frame, and then does what follows it.
    fn run(&self, commands: &[&str]) {
        for command in commands {
            self.catalogue.run_command(command).unwrap();
        }
        self.catalogue.deliver_changes();
    }

    /// Title, text and progress of the tasks.
    fn tasks(&self) -> Vec<(String, String, Option<f32>)> {
        let tasks = self.catalogue.tasks().into_iter();
        tasks.map(|t| (t.title, t.text, t.progress)).collect()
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
fn task____updated_in_the_same_frame____is_shown_and_ends(#[case] library: ModuleLibrary) {
    let fixture = Fixture::new(&library);

    fixture.run(&["one.start-task", "one.step-task", "two.start-fixed-task"]);

    let expected = [
        ("A task".to_owned(), "1 of 2".to_owned(), Some(0.5)),
        ("A fixed task".to_owned(), String::new(), None),
    ];
    assert_eq!(fixture.tasks(), expected);
    assert!(fixture.ctx.has_requested_repaint());

    fixture.run(&["one.end-task"]);

    assert_eq!(fixture.tasks(), expected[1..]);
    assert_eq!(fixture.answer("one"), "the task was cancelled: false");
}

#[test]
fn task____cancelled____module_hears_it_once_and_ends_it() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run(&["one.start-task"]);
    let id = fixture.catalogue.tasks()[0].id;

    fixture.catalogue.cancel_task(id);
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.answer("one"), "the task was cancelled: true");
    assert!(fixture.catalogue.tasks()[0].cancelled);
    fixture.run(&["one.end-task"]);
    assert_eq!(fixture.tasks(), []);
    // No second answer.
    assert_eq!(fixture.answer("one"), "done");
    fixture.run(&["one.end-task"]);
    assert_eq!(fixture.answer("one"), "not found");
}

#[test]
fn work____of_a_thread____goes_on_until_it_is_cancelled() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    let wait = |until: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !until() {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5));
            fixture.catalogue.deliver_changes();
        }
    };

    fixture.run(&["one.work"]);
    // It says how far it is, without a panel.
    wait(&|| fixture.tasks()[0].2.is_some_and(|progress| progress > 0.0));
    fixture
        .catalogue
        .cancel_task(fixture.catalogue.tasks()[0].id);
    // It would take 10 seconds otherwise.
    wait(&|| fixture.catalogue.tasks().is_empty());

    assert_eq!(fixture.answer("one"), "the task was cancelled: true");
}

#[test]
fn module_fails____while_a_thread_works____leaves_no_task_and_no_text() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));
    fixture.run(&["one.work", "one.status", "one.warn", "two.start-task"]);
    let id = fixture.catalogue.tasks()[0].id;
    assert_eq!(
        fixture.catalogue.status_text().as_deref(),
        Some("crashy is well")
    );

    fixture.catalogue.run_command("one.panic").unwrap_err();
    fixture.catalogue.deliver_changes();

    assert_eq!(
        fixture.tasks(),
        [("A task".to_owned(), String::new(), None)]
    );
    assert_eq!(fixture.catalogue.status_text(), None);
    // It is still true.
    assert_eq!(fixture.catalogue.notices()[0].level, NoticeLevel::Warning);
    // The user was quick.
    fixture.catalogue.cancel_task(id);
    // The thread goes on for a moment, and wakes the shell.
    thread::sleep(Duration::from_millis(250));
    fixture.catalogue.deliver_changes();
    assert_eq!(fixture.catalogue.tasks().len(), 1);
}

#[test]
fn text_and_notifications____of_two_modules____are_kept_apart() {
    let fixture = Fixture::new(&ModuleLibrary::build("crashy"));

    fixture.run(&["one.status", "two.notify", "one.notify", "two.notify"]);
    fixture.run(&["two.clear-status"]);

    assert_eq!(
        fixture.catalogue.status_text().as_deref(),
        Some("crashy is well")
    );
    let notices = fixture.catalogue.notices();
    let modules: Vec<&str> = notices.iter().map(|n| n.module.as_str()).collect();
    assert_eq!(modules, ["two", "one"]);

    fixture.catalogue.close_notice(notices[0].id);
    fixture.run(&["one.clear-status"]);

    assert_eq!(fixture.catalogue.notices(), notices[1..]);
    assert_eq!(fixture.catalogue.status_text(), None);
}
