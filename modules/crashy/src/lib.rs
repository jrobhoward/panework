//! A modshell module that fails on purpose, to try out how the shell copes. It panics by design, unlike
//! any other code in this project.
//!
//! Tests bundle it several times under different IDs. So it only looks at the last part of a command ID:
//!
//! - `panic` panics.
//! - `cycle` asks the service `peer.relay` to run the same command, which this module is still busy with.
//! - `animate` makes the panels ask for a new frame all the time.
//! - `slow` makes each frame take 20 ms longer, until it is run again.
//! - `later` starts a thread that asks for a redraw after a moment.
//! - `picture` shows a picture for a single frame.
//! - `announce` reports that the service `peer.relay` changed.
//! - `select` selects a text, and `select-fatal` one that makes other instances panic. `deselect` selects
//!   nothing.
//! - `delete-note` selects note 1 of the module `notes`, and has it deleted at once.
//! - `run-needy` runs the command `peer.needy`. `needy` does nothing.
//! - `peer-refuse` and `peer-panic` ask the service to refuse the request, or to panic.
//!
//! When a service changes, it counts that. If the name of the service ends with `.fatal`, it panics.
//!
//! The answer to the last call is shown in the panel, and is also the module's saved state. A saved state
//! that starts with `bad` is refused.

use std::time::Duration;
use std::{mem, thread};

use modshell_sdk::egui::{CentralPanel, Color32, ColorImage, TextureOptions, Ui};
use modshell_sdk::{
    CallError, Host, SelectionItem, ServiceError, StateError, UiModule, export_module,
};

/// Provided by another instance of this module in tests.
const PEER: &str = "peer.relay";

#[derive(Default)]
struct Crashy {
    answer: String,
    /// How often a service or the selection has changed.
    changes: u32,
    animate: bool,
    slow: bool,
    show_picture: bool,
}

impl UiModule for Crashy {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, host: &Host) {
        CentralPanel::default().show(ui, |ui| {
            ui.label("This module fails on purpose. The shell and the other modules should go on.");
            if ui.button("Crash").clicked() {
                panic!("the Crash button was clicked");
            }
            if ui.button("Call itself").clicked() {
                self.answer = answer(host.run_command("crashy.panic").map(|()| Vec::new()));
            }
            if self.animate {
                ui.ctx().request_repaint();
            }
            if self.slow {
                thread::sleep(Duration::from_millis(20));
            }
            if mem::take(&mut self.show_picture) {
                let image = ColorImage::filled([8, 8], Color32::RED);
                // Dropped at the end of this frame.
                let picture = ui
                    .ctx()
                    .load_texture("picture", image, TextureOptions::LINEAR);
                ui.image(&picture);
            }
            if !self.answer.is_empty() {
                ui.label(format!("The shell answered: {}", self.answer));
            }
        });
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        let result = match command_id.rsplit('.').next() {
            Some("panic") => panic!("the command {command_id} was run"),
            Some("cycle") => host.call_service(PEER, "run_command", command_id.as_bytes()),
            Some("animate") => return self.animate = true,
            Some("slow") => return self.slow = !self.slow,
            Some("picture") => return self.show_picture = true,
            Some("later") => {
                let host = host.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(50));
                    host.request_repaint();
                });
                return;
            }
            Some("announce") => host.service_changed(PEER).map(|()| Vec::new()),
            Some("select") => select(host, "crashy.text", "a text"),
            Some("select-fatal") => select(host, "crashy.fatal", "a text"),
            Some("deselect") => host.set_selection(&[]).map(|()| Vec::new()),
            Some("delete-note") => select(host, "notes.note", "1")
                .and_then(|_| host.run_command("notes.delete").map(|()| Vec::new())),
            Some("run-needy") => host.run_command("peer.needy").map(|()| Vec::new()),
            Some("peer-refuse") => host.call_service(PEER, "refuse", b""),
            Some("peer-panic") => host.call_service(PEER, "panic", b""),
            _ => return,
        };
        self.answer = answer(result);
    }

    fn service(
        &mut self,
        _service: &str,
        method: &str,
        request: &[u8],
        host: &Host,
    ) -> Result<Vec<u8>, ServiceError> {
        match method {
            "run_command" => {
                let command_id = str::from_utf8(request).map_err(ServiceError::new)?;
                let result = host.run_command(command_id).map(|()| Vec::new());
                Ok(format!("the command was: {}", answer(result)).into_bytes())
            }
            "panic" => panic!("the method panic was called"),
            _ => Err(ServiceError::new("refused on purpose")),
        }
    }

    fn service_changed(&mut self, service: &str, _host: &Host) {
        assert!(!service.ends_with(".fatal"), "{service} changed");
        self.changes += 1;
        self.answer = format!("{service} changed, number {}", self.changes);
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        let kinds: Vec<&str> = items.iter().map(|item| item.kind.as_str()).collect();
        assert!(
            !kinds.contains(&"crashy.fatal"),
            "crashy.fatal was selected"
        );
        self.changes += 1;
        self.answer = format!("selected {kinds:?}, number {}", self.changes);
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.answer.clone().into_bytes()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        if state.starts_with(b"bad") {
            return Err(StateError::new("refused on purpose"));
        }
        self.answer = String::from_utf8(state.to_vec()).map_err(StateError::new)?;
        Ok(())
    }
}

fn select(host: &Host, kind: &str, data: &str) -> Result<Vec<u8>, CallError> {
    let item = SelectionItem {
        kind: kind.to_owned(),
        data: data.as_bytes().to_vec(),
    };
    host.set_selection(&[item]).map(|()| Vec::new())
}

fn answer(result: Result<Vec<u8>, CallError>) -> String {
    match result {
        Ok(response) if response.is_empty() => "done".to_owned(),
        Ok(response) => String::from_utf8_lossy(&response).into_owned(),
        Err(error) => error.to_string(),
    }
}

export_module!(Crashy);
