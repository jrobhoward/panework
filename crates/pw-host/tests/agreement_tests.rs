//! The harness for tests of modules is worth something only if it does what the shell does. So the module `crashy` has
//! a list of steps, with what should come of each. Its own test runs them with the harness, and this one with the shell.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::env::temp_dir;
use std::time::{Duration, Instant};
use std::{fs, mem, thread};

use egui::{
    Context, Event, Pos2, RawInput, Rect, TouchDeviceId, TouchId, TouchPhase, UiBuilder, pos2, vec2,
};
use pw_host::{Catalogue, DialogChoice, DialogContent, Panel, StandardCommand, StateDir, Trust};
use pw_testing::{ModulesDir, button, click, secondary_button};
use tempfile::TempDir;

use crate::steps::{MODULE, See, Stage, Step, play};

#[path = "../../../modules/crashy/src/steps.rs"]
mod steps;

/// The other instance of `crashy`.
const PEER: &str = r#"{ "manifest_version": 1, "id": "peer", "version": "1.0.0", "abi": 2,
    "provides": [{ "service": "peer.relay", "version": "1.0.0" }],
    "contributes": {
        "commands": [{ "id": "peer.announce", "title": "T" }, { "id": "peer.select", "title": "T" },
            { "id": "peer.deselect", "title": "T" }],
        "panels": [{ "id": "peer.main", "title": "Main" }] } }"#;

/// Places in the panels.
const CALL_ITSELF: Pos2 = pos2(25.0, 71.0);
const DRAG_ME: Pos2 = pos2(25.0, 92.0);
const MIDDLE: Pos2 = pos2(400.0, 300.0);
/// How far the copy is to the right of the first panel.
const COPY_X: f32 = 800.0;

/// The shell shows the panel `a.main` all the time, and the first copy of the other one to the right of it.
struct Shell {
    ctx: Context,
    catalogue: Catalogue,
    panel: Panel,
    copy: Option<Panel>,
    /// How many frames of the panel there were at the last look.
    frames: u64,
    time: f64,
    state: TempDir,
    _modules: ModulesDir,
}

impl Shell {
    fn new() -> Self {
        let modules = ModulesDir::new()
            .with_module_as("a", "crashy", MODULE)
            .with_module_as("peer", "crashy", PEER);
        let state = TempDir::new().unwrap();
        let dir = Some(StateDir::new(state.path()));
        let ctx = Context::default();
        let catalogue = Catalogue::scan(&ctx, modules.path(), Trust::Anyone, dir);
        let mut shell = Self {
            panel: catalogue.create_panel("a.main").unwrap(),
            copy: None,
            ctx,
            catalogue,
            frames: 0,
            time: 0.0,
            state,
            _modules: modules,
        };
        shell.settle();
        shell
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 600.0))),
            time: Some(self.time),
            events,
            ..RawInput::default()
        };
        let left = Rect::from_min_size(Pos2::ZERO, vec2(COPY_X, 600.0));
        let mut output = self.ctx.run_ui(input, |ui| {
            ui.scope_builder(UiBuilder::new().max_rect(left), |ui| self.panel.show(ui));
            if let Some(copy) = &mut self.copy {
                let right = left.translate(vec2(COPY_X, 0.0));
                ui.scope_builder(UiBuilder::new().max_rect(right), |ui| copy.show(ui));
            }
        });
        output.textures_delta.clear();
        for panel_id in self.catalogue.take_panels_to_close() {
            self.copy = None;
            self.catalogue.close_panel(&panel_id);
        }
        self.catalogue.show_drag();
        self.catalogue.deliver_changes();
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.frame(vec![]);
        }
    }

    fn choose(&self, choice: DialogChoice) {
        let dialog = self.catalogue.dialogs()[0].id;
        self.catalogue.answer_dialog(dialog, choice);
    }
}

impl Stage for Shell {
    fn act(&mut self, step: Step) {
        let catalogue = &self.catalogue;
        match step {
            Step::Run(command) => catalogue.run_command(&format!("a.{command}")).unwrap(),
            Step::Select => catalogue.run_command("peer.select").unwrap(),
            Step::Deselect => catalogue.run_command("peer.deselect").unwrap(),
            Step::Change => catalogue.run_command("peer.announce").unwrap(),
            Step::Button(number) => self.choose(DialogChoice::Button(number)),
            Step::File(path) => self.choose(DialogChoice::File(path.into())),
            Step::Open(name) => {
                let opened = catalogue.open_file(&temp_dir().join(name));
                assert_eq!(opened.is_err(), name.starts_with("refused"));
            }
            Step::Nothing => self.choose(DialogChoice::Nothing),
            Step::NotShown(why) => self.choose(DialogChoice::NotShown(why.to_owned())),
            Step::Cancel => catalogue.cancel_task(catalogue.tasks()[0].id),
            Step::Undo(id) => {
                let undone = catalogue.run_in_panel(id, StandardCommand::Undo);
                undone.unwrap();
            }
            Step::Save(id) => catalogue.save_panel(id).unwrap(),
            Step::Close(id) => {
                self.copy = None;
                self.catalogue.close_panel(id);
            }
            Step::CallItself(id) => {
                let mut place = CALL_ITSELF;
                if id != "a.main" {
                    place.x += COPY_X;
                    if self.copy.is_none() {
                        self.copy = Some(catalogue.create_panel(id).unwrap());
                        self.settle();
                    }
                }
                for event in click(place) {
                    self.frame(vec![event]);
                }
            }
            Step::RightClick => {
                self.frame(vec![Event::PointerMoved(MIDDLE)]);
                for pressed in [true, false] {
                    self.frame(vec![secondary_button(MIDDLE, pressed)]);
                }
            }
            Step::LongTouch => {
                let finger = |phase| Event::Touch {
                    device_id: TouchDeviceId(1),
                    id: TouchId(1),
                    phase,
                    pos: MIDDLE,
                    force: None,
                };
                // winit's events also move the pointer.
                let pointer = Event::PointerMoved(MIDDLE);
                self.frame(vec![
                    finger(TouchPhase::Start),
                    pointer,
                    button(MIDDLE, true),
                ]);
                for _ in 0..60 {
                    self.frame(vec![]);
                }
                let lifted = [
                    finger(TouchPhase::End),
                    button(MIDDLE, false),
                    Event::PointerGone,
                ];
                self.frame(lifted.to_vec());
            }
            Step::CloseMenu => catalogue.close_context_menu(),
            Step::Drag => {
                self.frame(vec![Event::PointerMoved(DRAG_ME)]);
                self.frame(vec![button(DRAG_ME, true)]);
                self.frame(vec![Event::PointerMoved(MIDDLE)]);
                self.frame(vec![]);
                self.frame(vec![button(MIDDLE, false)]);
            }
            Step::Idle => {}
            Step::Exit => catalogue.close(),
        }
        self.settle();
    }

    fn last_answer(&mut self) -> String {
        self.catalogue.save();
        // Nothing is saved as long as there is nothing to save.
        let file = self.state.path().join("module-a.state");
        fs::read_to_string(file).unwrap_or_default()
    }

    fn see(&mut self, what: See) -> String {
        let catalogue = &self.catalogue;
        match what {
            See::Drawn => {
                let before = mem::replace(&mut self.frames, self.panel.frames());
                (self.frames > before).to_string()
            }
            See::DrawnLater => {
                let start = Instant::now();
                while self.panel.frames() == self.frames {
                    assert!(start.elapsed() < Duration::from_secs(10));
                    thread::sleep(Duration::from_millis(5));
                    self.frame(vec![]);
                }
                "true".to_owned()
            }
            See::HasSelection => catalogue.can_run_command("a.needy").to_string(),
            See::Properties => {
                let pages = catalogue.properties_pages().into_iter();
                let pages: Vec<&str> = pages.map(|page| page.id.as_str()).collect();
                pages.join(", ")
            }
            See::Menu => {
                let menu = catalogue.context_menu();
                let commands = menu.iter().flat_map(|menu| menu.groups.iter().flatten());
                let commands: Vec<&str> = commands.map(|command| command.id.as_str()).collect();
                commands.join(", ")
            }
            See::Dialog => {
                let dialog = catalogue.dialogs().into_iter().next();
                dialog.map_or_else(String::new, |dialog| {
                    let about = match &dialog.content {
                        DialogContent::Question { buttons, .. } => buttons.join(", "),
                        DialogContent::SaveFile { file_name, .. } => file_name.clone(),
                        _ => String::new(),
                    };
                    format!("{}: {about}", dialog.title)
                })
            }
            See::Status => catalogue.status_text().unwrap_or_default(),
            See::Notices => catalogue.notices().len().to_string(),
            See::Tasks => {
                let tasks = catalogue.tasks().into_iter().map(|task| {
                    let (title, text) = (task.title, task.text);
                    format!("{title}: {text}, {:?}, {}", task.progress, task.cancelled)
                });
                tasks.collect::<Vec<_>>().join("\n")
            }
            See::Title(id) => {
                let title = catalogue.panel_title(id);
                format!("{title}, {}", catalogue.is_modified(id))
            }
            See::CanUndo(id) => {
                let can = catalogue.can_run_in_panel(id, StandardCommand::Undo);
                can.to_string()
            }
            See::Takes(keys) => {
                let taken = self.panel.taken_keys().iter();
                taken
                    .map(ToString::to_string)
                    .any(|one| one == keys)
                    .to_string()
            }
        }
    }
}

#[test]
fn shell____same_steps_as_in_the_harness____have_the_same_results() {
    let mut shell = Shell::new();

    play(&mut shell);

    assert!(shell.catalogue.problems().is_empty());
}
