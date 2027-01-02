#![allow(non_snake_case)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use super::*;
use crate::egui::{
    Align2, CentralPanel, Color32, FontId, Key, Modifiers, ScrollArea, Sense, Ui, pos2, vec2,
};
use crate::{CallError, StandardCommand};

const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "test", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "peer.words", "version": "^1.0" },
        { "service": "shell.commands", "version": "^1.0" }],
    "contributes": {
        "commands": [{ "id": "test.show", "title": "Show", "panel": "test.main" },
            { "id": "test.open", "title": "Open" }, { "id": "test.ask", "title": "Ask" },
            { "id": "test.close", "title": "T" }, { "id": "test.close-modified", "title": "T" }],
        "panels": [{ "id": "test.main", "title": "Main" }, { "id": "test.copy", "title": "Copy", "many": true }],
        "settings": [{ "id": "test.page", "title": "Test" }],
        "properties": [{ "id": "test.properties", "kind": "test.item", "title": "Test" }] } }"#;

const ONE: Method<String, String> = Method::new("peer.words", "one");
const TWO: Method<String, String> = Method::new("peer.words", "two");
/// The manifest does not have this service.
const OTHER: Method<(), String> = Method::new("peer.other", "one");

/// A module with a bit of everything.
#[derive(Default)]
struct Module {
    name: String,
    is_loud: bool,
    clicks: u32,
    double_clicks: u32,
    keys: u32,
    asked: Option<RequestId<String>>,
    answer: String,
    /// Changed by other threads.
    count: Arc<AtomicU32>,
}

impl UiModule for Module {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        CentralPanel::default().show(ui, |ui| {
            if panel_id == "test.page" {
                ui.checkbox(&mut self.is_loud, "Loud");
                return;
            }
            let label = ui.label("Name");
            ui.text_edit_singleline(&mut self.name)
                .labelled_by(label.id);
            let greeting = format!("Hello {}", self.name);
            ui.label(if self.is_loud {
                greeting.to_uppercase()
            } else {
                greeting
            });
            // The label has the same name as the button.
            ui.label("Count");
            let button = ui.button("Count");
            self.clicks += u32::from(button.clicked());
            self.double_clicks += u32::from(button.double_clicked());
            self.keys += u32::from(ui.input(|input| {
                input.key_pressed(Key::K) && input.modifiers.matches_logically(Modifiers::CTRL)
            }));
            ui.label(format!("{} clicks", self.clicks));
            if ui.button("Call").clicked() {
                let answer = host.call_service(ONE, &"now".to_owned());
                self.answer = describe(answer);
            }
            if ui.button("Call another").clicked() {
                self.answer = describe(host.call_service(OTHER, &()));
            }
            ui.label(&self.answer);
            ui.label(format!("{} of others", self.count.load(Ordering::Acquire)));
            let (rect, _) = ui.allocate_exact_size(vec2(200.0, 20.0), Sense::hover());
            let font = FontId::proportional(14.0);
            ui.painter()
                .text(rect.min, Align2::LEFT_TOP, "Painted", font, Color32::WHITE);
            ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                for row in 0..100 {
                    let _ = ui.button(format!("Row {row}"));
                }
            });
            let _ = (ui.button("Twice"), ui.button("Twice"));
            if ui.input(|input| input.pointer.has_pointer()) {
                ui.label("The pointer is here");
            }
        });
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        match command_id {
            "test.open" => {
                let copy = host.open_panel("test.copy").unwrap();
                host.set_panel(&copy, "A copy", true).unwrap();
                host.set_available_commands(&copy, &[StandardCommand::Undo])
                    .unwrap();
                // It is not open.
                let other = host.set_panel("test.copy#9", "", true);
                assert_eq!(other, Err(CallError::NotFound));
            }
            "test.close" | "test.close-modified" => {
                let is_modified = command_id == "test.close-modified";
                host.set_panel("test.copy#1", "", is_modified).unwrap();
                host.close_panel("test.copy#1").unwrap();
            }
            "test.ask" => {
                self.asked = host.request_service(TWO, &"later".to_owned()).ok();
            }
            _ => {}
        }
    }

    fn answered(&mut self, answer: Answer, _host: &Host) {
        if let Some(answer) = self.asked.and_then(|asked| answer.to(asked)) {
            self.answer = describe(answer);
        }
    }

    fn service_changed(&mut self, service: &str, _host: &Host) {
        self.answer = format!("{service} has changed");
    }

    fn woken(&mut self, _host: &Host) {
        self.answer = "woken".to_owned();
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.name.clone().into_bytes()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        self.name = String::from_utf8(state.to_vec()).map_err(StateError::new)?;
        Ok(())
    }
}

fn describe<E: ToString>(answer: Result<String, E>) -> String {
    match answer {
        Ok(answer) => format!("answer: {answer}"),
        Err(error) => format!("error: {}", error.to_string()),
    }
}

fn harness() -> Harness<Module> {
    Harness::new(MANIFEST)
}

/// The message of the panic in `step`.
pub(super) fn failure<T>(step: impl FnOnce() -> T) -> String {
    let panic = catch_unwind(AssertUnwindSafe(step)).err().unwrap();
    match panic.downcast::<String>() {
        Ok(message) => *message,
        Err(panic) => (*panic.downcast::<&str>().unwrap()).to_owned(),
    }
}

#[test]
fn leave____pointer_was_in_the_panel____is_gone() {
    let mut test = harness();
    let mut panel = test.panel("test.main");
    panel.hover_at(pos2(10.0, 10.0));
    assert!(panel.shows("The pointer is here"));

    panel.leave();

    assert!(!panel.shows("The pointer is here"));
}

#[test]
fn click____button____reacts_once_for_each() {
    let mut test = harness();
    let mut panel = test.panel("test.main");

    panel.click("Count");
    panel.click("Count");

    assert!(panel.shows("2 clicks"), "{}", panel.text());
    assert_eq!(test.module.double_clicks, 0);
}

#[test]
fn double_click____button____is_one() {
    let mut test = harness();

    test.panel("test.main").double_click("Count");

    assert_eq!(test.module.double_clicks, 1);
}

#[test]
fn type_text____field_with_a_label____changes_the_panel() {
    let mut test = harness();
    let mut panel = test.panel("test.main");

    panel.click("Name");
    // Clicks only focus the field, not its label.
    let field = panel.widget("Name");
    panel.type_text("Wörld");

    assert_eq!(field.value, "");
    assert_eq!(panel.widget("Name").value, "Wörld");
    assert!(panel.shows("Hello Wörld"));
}

#[test]
fn type_text____no_focus____is_refused() {
    let mut test = harness();

    let failure = failure(|| test.panel("test.main").type_text("a"));

    assert!(
        failure.contains("does not have the keyboard focus"),
        "{failure}"
    );
}

#[test]
fn press_key____with_a_modifier____arrives() {
    let mut test = harness();
    test.command("test.show");

    let mut panel = test.panel("test.main");
    panel.press_key(Key::K, Modifiers::NONE);
    panel.press_key(Key::K, Modifiers::CTRL);

    assert_eq!(test.module.keys, 1);
}

#[test]
fn widget____not_there_or_several____says_what_there_is() {
    let mut test = harness();
    let mut panel = test.panel("test.main");

    let missing = failure(|| panel.click("Cuont"));
    let several = failure(|| panel.click("Twice"));
    let hidden = failure(|| panel.click("Row 50"));

    assert!(
        missing.starts_with("nothing is called \"Cuont\" in the panel test.main"),
        "{missing}"
    );
    assert!(missing.contains("\nCount\n"), "{missing}");
    assert!(several.starts_with("2 things are called"), "{several}");
    assert!(hidden.starts_with("\"Row 50\" can't be seen"), "{hidden}");
}

#[test]
fn widget____painted_text____has_its_place() {
    let mut test = harness();
    let panel = test.panel("test.main");

    let painted = panel.widget("Painted");

    assert!(painted.rect.is_positive());
    assert!(!panel.shows("Row 50") && panel.shows("Row 1"));
}

#[test]
fn panel____settings_page____changes_the_other_panel() {
    let mut test = harness();
    assert!(test.panel("test.main").shows("Hello"));

    let mut page = test.panel("test.page");
    assert_eq!(page.widget("Loud").on, Some(false));
    page.click("Loud");

    assert_eq!(page.widget("Loud").on, Some(true));
    assert!(test.panel("test.main").shows("HELLO"));
}

#[test]
fn properties_pages____item_selected____are_those_for_its_kind() {
    let mut test = harness();
    assert!(test.properties_pages().is_empty());

    test.select(&[SelectionItem {
        kind: "test.item".to_owned(),
        data: Vec::new(),
    }]);

    assert_eq!(test.properties_pages(), ["test.properties"]);
    // It can be drawn.
    test.panel("test.properties").check_current();
}

#[test]
fn panel____not_in_the_manifest____is_refused() {
    let mut test = harness();

    let failure = failure(|| drop(test.panel("test.mian")));

    assert!(failure.contains("no panel or page"), "{failure}");
}

#[test]
fn serve____call_and_request____are_answered() {
    let mut test = harness();
    test.serve("peer.words", |request| {
        request
            .answer(ONE, |words| Ok(format!("one {words}")))
            .later(TWO, |words, reply| reply.send(Ok(format!("two {words}"))));
    });

    test.panel("test.main").click("Call");
    assert!(test.panel("test.main").shows("answer: one now"));
    test.command("test.ask");
    assert!(test.panel("test.main").shows("answer: two later"));
}

#[test]
fn serve____error_or_nobody____is_what_the_shell_would_say() {
    let mut test = harness();
    let mut panel = test.panel("test.main");

    panel.click("Call");
    assert!(panel.shows("error: the other module failed"));
    panel.click("Call another");
    let expected = describe(Err(CallError::NotFound));
    assert!(panel.shows(&expected), "{}", panel.text());

    test.command("test.ask");
    // It waits, since nobody answers.
    assert!(test.panel("test.main").shows(&expected));
    test.serve("peer.words", |request| {
        request.answer(TWO, |_| Err(ServiceError::new("no words")));
    });
    assert!(test.panel("test.main").shows("error: no words"));
    test.service_changed("peer.words");
    assert!(test.panel("test.main").shows("peer.words has changed"));
}

#[test]
fn serve____not_required____is_refused() {
    let mut test = harness();

    let failure = failure(|| test.serve("peer.other", drop));

    assert!(failure.contains("does not require"), "{failure}");
}

#[test]
fn serve____assertion_fails____fails_the_test() {
    let mut test = harness();
    test.serve("peer.words", |_| panic!("asked for the wrong thing"));

    let failure = failure(|| test.panel("test.main").click("Call"));

    assert_eq!(failure, "asked for the wrong thing");
}

#[test]
fn command____opens_a_copy____is_there_with_its_title() {
    let mut test = harness();

    test.command("test.open");
    test.command("test.open");

    assert!(test.panel("test.copy#2").shows("Hello"));
    let copy = test.panel("test.copy#1");
    assert_eq!(
        (copy.title().as_str(), copy.is_modified()),
        ("A copy", true)
    );
    assert!(copy.can(StandardCommand::Undo) && !copy.can(StandardCommand::Find));
    assert_eq!(test.panel("test.main").title(), "Main");
}

/// The shell does not draw a panel without a reason, so a module that forgets to say so shows something old.
#[test]
fn panel____changed_by_a_thread____is_drawn_again_only_if_asked_for() {
    let mut test = harness();
    assert!(test.panel("test.main").shows("0 of others"));

    test.module.count.store(1, Ordering::Release);
    test.settle();
    assert!(test.panel("test.main").shows("0 of others"));
    let old = failure(|| test.panel("test.main").check_current());
    assert!(
        old.contains("0 of others") && old.contains("1 of others"),
        "{old}"
    );
    test.panel("test.main").check_current();
    test.module.count.store(2, Ordering::Release);

    let waker = test.host.waker();
    thread::spawn(move || waker.wake()).join().unwrap();
    test.settle();
    let panel = test.panel("test.main");
    assert!(panel.shows("2 of others") && panel.shows("woken"));
}

#[test]
fn harness____module_that_starts_with_the_shell____is_woken_after_its_state_is_back() {
    let manifest = MANIFEST.replacen("\"abi\": 2", "\"abi\": 2, \"start\": true", 1);
    assert_ne!(manifest, MANIFEST);
    let mut test = Harness::<Module>::new(&manifest);

    test.restore(b"saved").unwrap();
    assert_eq!(test.module.answer, "");
    test.settle();

    assert_eq!(
        (test.module.name.as_str(), test.module.answer.as_str()),
        ("saved", "woken")
    );
    // Only once.
    test.module.answer.clear();
    test.settle();
    assert_eq!(test.module.answer, "");
}

#[test]
fn restore____saved_state____is_there_before_the_first_frame() {
    let mut test = harness();
    test.command("test.show");
    let mut panel = test.panel("test.main");
    panel.click("Name");
    panel.type_text("Ada");
    let state = test.save();

    let mut test = harness();
    test.restore(&state).unwrap();

    assert!(test.panel("test.main").shows("Hello Ada"));
    assert!(test.restore(&[0xff]).is_err());
}

#[test]
fn resize____small_panel____hides_what_does_not_fit() {
    let mut test = harness();
    let mut panel = test.panel("test.main");
    assert!(panel.shows("Painted"));

    panel.resize(vec2(300.0, 60.0));

    assert!(!panel.shows("Painted") && panel.shows("Name"));
}

#[test]
fn new____manifest_for_another_shell____is_refused() {
    let manifest = MANIFEST.replace("\"abi\": 2", "\"abi\": 3");

    let failure = failure(|| Harness::<Module>::new(&manifest));

    assert!(failure.contains("another version"), "{failure}");
}

#[test]
fn pass____nothing_happens____draws_nothing() {
    let mut test = harness();
    let before = test.panel("test.main").frames();

    test.pass(Duration::from_secs(5));
    assert_eq!(test.panel("test.main").frames(), before);

    // A panel that was closed may have missed something.
    test.panel("test.main").close();
    assert_eq!(test.panel("test.main").frames(), before + 1);
}

#[test]
fn with_module____module_without_default____runs() {
    struct Labelled(String);

    impl UiModule for Labelled {
        fn ui(&mut self, _panel_id: &str, ui: &mut Ui, _host: &Host) {
            ui.label(&self.0);
        }
    }

    let mut test = Harness::with_module(Labelled("from the test".to_owned()), MANIFEST);

    assert!(test.panel("test.main").shows("from the test"));
}

#[test]
fn close_panel____by_the_module____leaves_one_with_changes_open() {
    let mut test = harness();
    test.command("test.open");

    test.command("test.close-modified");
    assert!(test.is_open("test.copy#1"));
    test.command("test.close");

    assert!(!test.is_open("test.copy#1"));
}
