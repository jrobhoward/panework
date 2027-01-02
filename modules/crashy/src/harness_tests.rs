//! The steps with the harness. `crates/pw-host/tests/agreement_tests.rs` runs them with the real shell.
#![allow(non_snake_case)]

use std::env::temp_dir;

use panework::egui::pos2;
use panework::testing::{DialogChoice, DialogContent, Harness};

use super::*;
use crate::steps::{MODULE, See, Stage, Step, play};

const MAIN: &str = "a.main";

struct Stand {
    test: Harness<Crashy>,
    /// How many frames of the panel there were at the last look.
    frames: u64,
}

impl Stage for Stand {
    fn act(&mut self, step: Step) {
        match step {
            Step::RightClick => self.test.panel(MAIN).right_click_at(pos2(400.0, 300.0)),
            Step::LongTouch => self.test.panel(MAIN).long_touch_at(pos2(400.0, 300.0)),
            Step::CloseMenu => self.test.close_menu(),
            Step::CallItself(id) => self.test.panel(id).click("Call itself"),
            Step::Drag => {
                let middle = pos2(400.0, 300.0);
                let dragged = self.test.panel(MAIN).drag("Drag me", middle);
                assert_eq!(dragged.unwrap().label, "a label");
            }
            Step::Idle => self.test.pass(Duration::from_millis(500)),
            Step::Run(command) => self.test.command(&format!("a.{command}")),
            Step::Select => self.test.select(&[item(TEXT, "a text")]),
            Step::Deselect => self.test.select(&[]),
            Step::Change => self.test.service_changed(PEER),
            Step::Button(number) => self.test.answer_dialog(DialogChoice::Button(number)),
            Step::File(path) => self.test.answer_dialog(DialogChoice::File(path.into())),
            Step::Open(name) => {
                let opened = self.test.open_file(temp_dir().join(name));
                assert_eq!(opened.is_err(), name.starts_with("refused"));
            }
            Step::Nothing => self.test.answer_dialog(DialogChoice::Nothing),
            Step::NotShown(why) => self
                .test
                .answer_dialog(DialogChoice::NotShown(why.to_owned())),
            Step::Cancel => self.test.cancel_task(self.test.tasks()[0].id),
            Step::Undo(id) => self.test.panel(id).standard_command(StandardCommand::Undo),
            Step::Save(id) => self.test.panel(id).save().unwrap(),
            Step::Close(id) => self.test.panel(id).close(),
            Step::Exit => self.test.closing(),
        }
    }

    fn last_answer(&mut self) -> String {
        String::from_utf8(self.test.save()).unwrap()
    }

    fn see(&mut self, what: See) -> String {
        match what {
            See::Drawn => {
                let before = mem::replace(&mut self.frames, self.test.panel(MAIN).frames());
                (self.frames > before).to_string()
            }
            See::DrawnLater => {
                let before = self.frames;
                let is_drawn = |test: &mut Harness<_>| test.panel(MAIN).frames() > before;
                self.test.wait_until(is_drawn);
                "true".to_owned()
            }
            See::HasSelection => (!self.test.selection().is_empty()).to_string(),
            See::Properties => self.test.properties_pages().join(", "),
            See::Menu => self.test.menu().unwrap_or_default().join(", "),
            See::Dialog => self.test.dialog().map_or_else(String::new, |dialog| {
                let about = match &dialog.content {
                    DialogContent::Question { buttons, .. } => buttons.join(", "),
                    DialogContent::SaveFile { file_name, .. } => file_name.clone(),
                    _ => String::new(),
                };
                format!("{}: {about}", dialog.title)
            }),
            See::Status => self.test.status().unwrap_or_default(),
            See::Notices => self.test.notices().len().to_string(),
            See::Tasks => {
                let tasks = self.test.tasks().into_iter().map(|task| {
                    let (title, text) = (task.title, task.text);
                    format!("{title}: {text}, {:?}, {}", task.progress, task.cancelled)
                });
                tasks.collect::<Vec<_>>().join("\n")
            }
            See::Title(id) => {
                let panel = self.test.panel(id);
                format!("{}, {}", panel.title(), panel.is_modified())
            }
            See::CanUndo(id) => self.test.panel(id).can(StandardCommand::Undo).to_string(),
            See::Takes(keys) => self.test.panel(MAIN).takes(keys).to_string(),
        }
    }
}

#[test]
fn harness____same_steps_as_in_the_shell____have_the_same_results() {
    let mut test = Harness::new(MODULE);
    // Open from the start, as in the shell.
    test.panel(MAIN);
    // As the other instance of this module does in the shell.
    let mut ignored = Vec::new();
    test.serve(PEER, move |request| {
        let caller = request.caller().to_owned();
        request
            .answer(peer("who"), |_| Ok(format!("called by {caller}")))
            .answer(peer("refuse"), |_| {
                Err(ServiceError::new("refused on purpose"))
            })
            .later(peer("never"), |_, reply| ignored.push(reply));
    });

    play(&mut Stand { test, frames: 0 });
}
