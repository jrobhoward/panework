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
//! - `panic-on-drop` makes it panic when something is dropped on its panel.
//! - `drag-other` changes the kind of what can be dragged to one that no module accepts.
//! - `peer-refuse` and `peer-panic` ask the service to refuse the request, or to panic.
//!
//! When a service changes, it counts that. If the name of the service ends with `.fatal`, it panics.
//!
//! A text can be dragged out of the panel, to any module that takes text, and dropped on it. Notes and files can be dropped on it too.
//!
//! The answer to the last call is shown in the panel, and is also the module's saved state. A saved state
//! that starts with `bad` is refused.

use std::time::Duration;
use std::{mem, thread};

use modshell_sdk::egui::{Button, CentralPanel, Color32, ColorImage, Sense, TextureOptions, Ui};
use modshell_sdk::{
    CallError, DropZone, Host, SelectionItem, ServiceError, StateError, UiModule, export_module,
    kind,
};

/// Provided by another instance of this module in tests.
const PEER: &str = "peer.relay";
/// The kind of item that this module selects and drags.
const TEXT: &str = "crashy.text";

#[derive(Default)]
struct Crashy {
    answer: String,
    /// How often a service or the selection has changed.
    changes: u32,
    animate: bool,
    slow: bool,
    panic_on_drop: bool,
    drag_other: bool,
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
            if ui
                .add(Button::new("Drag me").sense(Sense::drag()))
                .drag_started()
            {
                let kinds = if self.drag_other {
                    vec!["crashy.other"]
                } else {
                    // The second one is for modules that know nothing of this one.
                    vec![TEXT, kind::TEXT]
                };
                let items: Vec<_> = kinds.iter().map(|kind| item(kind, "a text")).collect();
                self.answer = answer(host.start_drag("a label", &items).map(|()| Vec::new()));
            }
            match host.drop_zone(ui.max_rect(), &[TEXT, "notes.note", kind::FILE]) {
                DropZone::Hovered => drop(ui.label("It can be dropped here.")),
                DropZone::Dropped(items) => {
                    assert!(!self.panic_on_drop, "something was dropped");
                    // They are all the same thing in different forms.
                    let item = items
                        .first()
                        .map(|item| String::from_utf8_lossy(&item.data));
                    self.answer = format!("dropped {:?}", item.unwrap_or_default());
                }
                _ => {}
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
            Some("panic-on-drop") => return self.panic_on_drop = true,
            Some("drag-other") => return self.drag_other = true,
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
            Some("select") => select(host, TEXT, "a text"),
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

    fn drag_ended(&mut self, accepted: bool, _host: &Host) {
        self.answer = format!("the drag ended, accepted: {accepted}");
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
    host.set_selection(&[item(kind, data)]).map(|()| Vec::new())
}

fn item(kind: &str, data: &str) -> SelectionItem {
    SelectionItem {
        kind: kind.to_owned(),
        data: data.as_bytes().to_vec(),
    }
}

fn answer(result: Result<Vec<u8>, CallError>) -> String {
    match result {
        Ok(response) if response.is_empty() => "done".to_owned(),
        Ok(response) => String::from_utf8_lossy(&response).into_owned(),
        Err(error) => error.to_string(),
    }
}

export_module!(Crashy);
