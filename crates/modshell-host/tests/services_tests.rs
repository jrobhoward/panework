//! Modules that call each other, and what they save. The modules are two instances of `crashy`, whose
//! answer to the last call is its saved state.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "helper functions of tests are not covered by clippy.toml"
)]

use std::fs;

use egui::Context;
use modshell_host::{Catalogue, HostError, StateDir, Trust};
use modshell_testing::ModulesDir;
use tempfile::TempDir;

const CALLER: &str = r#"{ "manifest_version": 1, "id": "caller", "version": "1.0.0", "abi": 1,
    "requires": [{ "service": "peer.relay", "version": "^1" }],
    "contributes": {
        "commands": [
            { "id": "caller.cycle", "title": "C", "panel": "caller.main" },
            { "id": "caller.peer-refuse", "title": "R" },
            { "id": "caller.peer-panic", "title": "P" },
            { "id": "caller.panic", "title": "X" }
        ],
        "panels": [{ "id": "caller.main", "title": "Caller" }]
    } }"#;
const PEER: &str = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 1,
    "provides": [{ "service": "peer.relay", "version": "1.0.0" }],
    "contributes": { "panels": [{ "id": "peer.main", "title": "Peer" }] } }"#;

struct Fixture {
    catalogue: Catalogue,
    modules: ModulesDir,
    state: TempDir,
}

impl Fixture {
    fn new(caller: &str) -> Self {
        let modules = ModulesDir::new()
            .with_module_as("caller", "crashy", caller)
            .with_module_as("peer", "crashy", PEER);
        let state = TempDir::new().unwrap();
        Self {
            catalogue: scan(&modules, &state),
            modules,
            state,
        }
    }

    /// What the caller was answered.
    fn answer(&self) -> String {
        self.catalogue.save();
        self.saved("caller").unwrap()
    }

    fn saved(&self, module: &str) -> Option<String> {
        let file = format!("module-{module}.state");
        fs::read_to_string(self.state.path().join(file)).ok()
    }

    /// Starts again with the same modules and state.
    fn restart(&mut self) {
        self.catalogue = scan(&self.modules, &self.state);
    }

    fn problems(&self) -> Vec<String> {
        let problems = self.catalogue.problems();
        problems.iter().map(ToString::to_string).collect()
    }
}

fn scan(modules: &ModulesDir, state: &TempDir) -> Catalogue {
    let state = StateDir::new(state.path());
    Catalogue::scan(
        &Context::default(),
        modules.path(),
        Trust::Anyone,
        Some(state),
    )
}

#[test]
fn start_next____module_without_a_panel____is_called_once_with_its_host() {
    let start = r#""abi": 1, "start": true"#;
    let fixture = Fixture::new(&CALLER.replace(r#""abi": 1"#, start));

    assert!(fixture.catalogue.start_next());
    fixture.catalogue.save();
    let loaded = fixture.saved("caller");
    fixture.catalogue.deliver_changes();
    let called = fixture.answer();

    // An empty answer is not saved.
    assert_eq!(loaded, None);
    assert_eq!(called, "woken without a reason");
    // A module that is loaded for another reason hears nothing.
    fixture.catalogue.create_panel("peer.main").unwrap();
    fixture.catalogue.deliver_changes();
    fixture.catalogue.save();
    assert_eq!(fixture.saved("peer"), None);
}

#[test]
fn call_service____provider_calls_back____is_busy() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.answer(), "the command was: busy");
    assert_eq!(fixture.problems(), Vec::<String>::new());
    // Both still work.
    fixture.catalogue.run_command("caller.cycle").unwrap();
}

#[test]
fn call_service____provider_not_loaded____is_loaded() {
    let fixture = Fixture::new(CALLER);
    fixture.catalogue.create_panel("caller.main").unwrap();
    assert!(!fixture.catalogue.is_loaded("peer"));

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert!(fixture.catalogue.is_loaded("peer"));
}

#[test]
fn call_service____refused____provider_goes_on() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.peer-refuse").unwrap();

    assert_eq!(fixture.answer(), "the other module failed");
    assert_eq!(fixture.problems(), Vec::<String>::new());
    fixture.catalogue.run_command("caller.cycle").unwrap();
    assert_eq!(fixture.answer(), "the command was: busy");
}

#[test]
fn call_service____provider_panics____caller_goes_on() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.peer-panic").unwrap();
    assert_eq!(fixture.answer(), "the other module failed");
    // From now on, the provider refuses everything.
    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.answer(), "the other module failed");
    let problems = fixture.problems();
    assert!(problems[0].starts_with("peer: "), "{problems:?}");
}

#[test]
fn call_service____not_required_in_manifest____is_not_found() {
    let requires = r#""requires": [{ "service": "peer.relay", "version": "^1" }],"#;
    let fixture = Fixture::new(&CALLER.replace(requires, ""));

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.answer(), "not found");
    assert!(!fixture.catalogue.is_loaded("peer"));
}

#[test]
fn run_command____panics____is_a_problem_and_others_go_on() {
    let fixture = Fixture::new(CALLER);

    let error = fixture.catalogue.run_command("caller.panic").unwrap_err();

    assert!(matches!(error, HostError::Call { .. }));
    assert_eq!(fixture.problems().len(), 1);
    fixture.catalogue.create_panel("peer.main").unwrap();
}

#[test]
fn take_panels_to_show____command_with_panel____is_returned_once() {
    let fixture = Fixture::new(CALLER);

    fixture.catalogue.run_command("caller.cycle").unwrap();

    assert_eq!(fixture.catalogue.take_panels_to_show(), ["caller.main"]);
    assert!(fixture.catalogue.take_panels_to_show().is_empty());
}

#[test]
fn save____restarted____module_has_its_state_back() {
    let mut fixture = Fixture::new(CALLER);
    fixture.catalogue.run_command("caller.cycle").unwrap();
    let before = fixture.answer();
    fixture.restart();

    // Loads the module, which then saves what it was given.
    fixture.catalogue.create_panel("caller.main").unwrap();
    fs::remove_file(fixture.state.path().join("module-caller.state")).unwrap();

    assert_eq!(fixture.answer(), before);
}

#[test]
fn save____module_failed____keeps_the_older_state() {
    let fixture = Fixture::new(CALLER);
    fixture.catalogue.run_command("caller.cycle").unwrap();
    let before = fixture.answer();

    fixture.catalogue.run_command("caller.panic").unwrap_err();
    fixture.catalogue.save();

    assert_eq!(fixture.saved("caller"), Some(before));
}

#[test]
fn restore____state_is_refused____is_kept_under_another_name() {
    let fixture = Fixture::new(CALLER);
    let dir = fixture.state.path();
    fs::write(dir.join("module-caller.state"), "bad").unwrap();

    fixture.catalogue.run_command("caller.cycle").unwrap();
    let answer = fixture.answer();

    let kept = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let kept = kept.filter(|path| fs::read(path).is_ok_and(|contents| contents == b"bad"));
    assert_eq!(kept.count(), 1);
    assert_eq!(answer, "the command was: busy");
    let problems = fixture.problems();
    assert!(
        problems[0].contains("saved state can't be used"),
        "{problems:?}"
    );
}

/// Like [`PEER`], with commands that report a change and fail.
const ANNOUNCER: &str = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 1,
    "provides": [{ "service": "peer.relay", "version": "1.0.0" }],
    "contributes": { "commands": [
        { "id": "peer.announce", "title": "A" },
        { "id": "peer.panic", "title": "P" }
    ] } }"#;

impl Fixture {
    /// With a peer that can report a change. The caller is loaded, the peer is not.
    fn with_announcer() -> Self {
        let modules = ModulesDir::new()
            .with_module_as("caller", "crashy", CALLER)
            .with_module_as("peer", "crashy", ANNOUNCER);
        let state = TempDir::new().unwrap();
        let catalogue = scan(&modules, &state);
        catalogue.create_panel("caller.main").unwrap();
        Self {
            catalogue,
            modules,
            state,
        }
    }
}

#[test]
fn deliver_changes____changed_twice____users_hear_it_once() {
    let fixture = Fixture::with_announcer();

    fixture.catalogue.run_command("peer.announce").unwrap();
    fixture.catalogue.run_command("peer.announce").unwrap();
    fixture.catalogue.save();
    assert_eq!(fixture.saved("caller"), None);
    fixture.catalogue.deliver_changes();
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.answer(), "peer.relay changed, number 1");
    assert_eq!(fixture.problems(), Vec::<String>::new());
}

#[test]
fn deliver_changes____user_not_loaded____stays_unloaded() {
    let mut fixture = Fixture::with_announcer();
    fixture.restart();

    fixture.catalogue.run_command("peer.announce").unwrap();
    fixture.catalogue.deliver_changes();

    assert!(!fixture.catalogue.is_loaded("caller"));
}

#[test]
fn deliver_changes____provider_failed____users_hear_it_once() {
    let fixture = Fixture::with_announcer();

    fixture.catalogue.run_command("peer.panic").unwrap_err();
    fixture.catalogue.deliver_changes();
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.answer(), "peer.relay changed, number 1");
}

#[test]
fn deliver_changes____service_not_provided____is_refused() {
    let caller = CALLER.replace("caller.peer-refuse", "caller.announce");
    let fixture = Fixture::new(&caller);

    fixture.catalogue.run_command("caller.announce").unwrap();
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.answer(), "not found");
}

#[test]
fn deliver_changes____user_panics____is_a_problem_and_others_go_on() {
    let rename = |manifest: &str| manifest.replace("peer.relay", "peer.fatal");
    let modules = ModulesDir::new()
        .with_module_as("caller", "crashy", &rename(CALLER))
        .with_module_as("peer", "crashy", &rename(ANNOUNCER));
    let state = TempDir::new().unwrap();
    let catalogue = scan(&modules, &state);
    catalogue.create_panel("caller.main").unwrap();

    // A provider that fails counts as a change of its service.
    catalogue.run_command("peer.panic").unwrap_err();
    catalogue.deliver_changes();
    catalogue.deliver_changes();

    let problems = catalogue.problems();
    let sources: Vec<&str> = problems.iter().map(|p| p.source.as_str()).collect();
    assert_eq!(sources, ["peer", "caller"]);
}

/// Two modules that select things. They don't know of each other.
fn selecting() -> Fixture {
    let manifest = |id: &str| {
        let command = |name: &str| {
            let needs = if name == "needy" {
                r#""crashy.text""#
            } else {
                "null"
            };
            format!(r#"{{ "id": "{id}.{name}", "title": "T", "needs": {needs} }}"#)
        };
        let commands = [
            "select",
            "select-fatal",
            "deselect",
            "panic",
            "needy",
            "run-needy",
        ];
        let commands = commands.map(command);
        format!(
            r#"{{ "manifest_version": 1, "id": "{id}", "version": "1.0.0", "abi": 1,
                "contributes": {{
                    "commands": [{}],
                    "panels": [{{ "id": "{id}.main", "title": "T" }}]
                }} }}"#,
            commands.join(",")
        )
    };
    let modules = ModulesDir::new()
        .with_module_as("caller", "crashy", &manifest("caller"))
        .with_module_as("peer", "crashy", &manifest("peer"));
    let state = TempDir::new().unwrap();
    let catalogue = scan(&modules, &state);
    catalogue.create_panel("caller.main").unwrap();
    Fixture {
        catalogue,
        modules,
        state,
    }
}

impl Fixture {
    /// Runs a command, and what the shell does after a frame.
    fn run(&self, command_id: &str) {
        self.catalogue.run_command(command_id).unwrap();
        self.catalogue.deliver_changes();
    }
}

#[test]
fn set_selection____same_twice____others_hear_it_once() {
    let fixture = selecting();

    fixture.run("peer.select");
    fixture.run("peer.select");

    assert_eq!(fixture.answer(), r#"selected ["crashy.text"], number 1"#);
    // The one that selected it is not told.
    assert_eq!(fixture.saved("peer").as_deref(), Some("done"));
    assert_eq!(fixture.problems(), Vec::<String>::new());
}

#[test]
fn set_selection____taken_over____first_module_hears_it() {
    let fixture = selecting();

    fixture.run("caller.select");
    fixture.run("peer.select");

    assert_eq!(fixture.answer(), r#"selected ["crashy.text"], number 1"#);
}

#[test]
fn set_selection____nothing____clears_only_its_own() {
    let fixture = selecting();
    fixture.run("peer.select");

    fixture.run("caller.deselect");
    // Neither was told anything, so the answers are still those of the commands.
    assert_eq!(fixture.answer(), "done");
    assert_eq!(fixture.saved("peer").as_deref(), Some("done"));
    fixture.run("peer.deselect");

    assert_eq!(fixture.answer(), "selected [], number 2");
}

#[test]
fn set_selection____module_loaded_later____hears_it_at_once() {
    let fixture = selecting();
    fixture.run("caller.select");
    assert!(!fixture.catalogue.is_loaded("peer"));

    fixture.catalogue.create_panel("peer.main").unwrap();
    fixture.catalogue.save();

    let answer = fixture.saved("peer");
    assert_eq!(
        answer.as_deref(),
        Some(r#"selected ["crashy.text"], number 1"#)
    );
}

#[test]
fn set_selection____its_module_fails____is_cleared() {
    let fixture = selecting();
    fixture.run("peer.select");

    fixture.catalogue.run_command("peer.panic").unwrap_err();
    fixture.catalogue.deliver_changes();
    fixture.catalogue.deliver_changes();

    assert_eq!(fixture.answer(), "selected [], number 2");
}

#[test]
fn set_selection____other_module_panics____is_a_problem_and_others_go_on() {
    let fixture = selecting();

    fixture.run("peer.select-fatal");

    let problems = fixture.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("caller: "), "{problems:?}");
    fixture.run("peer.deselect");
}

#[test]
fn run_command____needed_item_not_selected____is_refused() {
    let fixture = selecting();
    let run = || fixture.catalogue.run_command("peer.needy");
    let can_run = || fixture.catalogue.can_run_command("peer.needy");

    assert!(!can_run());
    assert!(matches!(run(), Err(HostError::NotSelected { .. })));
    fixture.run("caller.run-needy");
    assert_eq!(fixture.answer(), "nothing suitable is selected");
    assert!(!fixture.catalogue.is_loaded("peer"));
    // Selected, but of another kind.
    fixture.run("caller.select-fatal");
    assert!(!can_run());

    assert_eq!(fixture.problems(), Vec::<String>::new());
}

#[test]
fn run_command____needed_item_selected____runs_until_it_is_not() {
    let fixture = selecting();
    fixture.run("caller.select");

    assert!(fixture.catalogue.can_run_command("peer.needy"));
    fixture.run("caller.run-needy");
    assert_eq!(fixture.answer(), "done");
    fixture.run("caller.deselect");

    assert!(!fixture.catalogue.can_run_command("peer.needy"));
}
