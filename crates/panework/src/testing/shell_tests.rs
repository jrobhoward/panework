//! What a module does with the shell and with other modules.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use rstest::rstest;

use crate::egui::{CentralPanel, Pos2, Rect, Ui, pos2};
use crate::status_line::NoticeLevel;
use crate::testing::testing_tests::failure;
use crate::testing::{DialogChoice, DialogContent, Harness};
use crate::{
    Answer, CallError, DropZone, Host, Method, Reply, Request, RequestId, SaveError, SelectionItem,
    ServiceError, StandardCommand, UiModule,
};

const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "test", "version": "1.0.0", "abi": 2,
    "requires": [{ "service": "peer.words", "version": "^1.0" }, { "service": "shell.commands", "version": "^1.0" },
        { "service": "shell.dialogs", "version": "^1.0" }, { "service": "shell.status", "version": "^1.0" },
        { "service": "shell.menus", "version": "^1.0" }],
    "provides": [{ "service": "test.store", "version": "1.0.0" }],
    "contributes": {
        "commands": [{ "id": "test.ask", "title": "Ask" }, { "id": "test.task", "title": "Work" },
            { "id": "test.other", "title": "Other" }, { "id": "test.needy", "title": "Needy", "needs": "a.b" },
            { "id": "test.select", "title": "Select" }],
        "context_menus": [{ "kind": "a.b", "command": "test.needy" }, { "kind": "a.b", "command": "test.ask" }],
        "panels": [{ "id": "test.main", "title": "Main" }, { "id": "test.copy", "title": "Copy", "many": true }] } }"#;
const MAIN: &str = "test.main";
/// A method of the module's service.
const fn own(name: &'static str) -> Method<(), String> {
    Method::new("test.store", name)
}
/// A method of another module.
const fn peer(name: &'static str) -> Method<String, String> {
    Method::new("peer.words", name)
}
/// Things can be dragged out of here.
const SOURCE: Rect = Rect::from_min_max(Pos2::ZERO, pos2(100.0, 100.0));
/// And in here.
const TARGET: Rect = Rect::from_min_max(pos2(200.0, 0.0), pos2(300.0, 100.0));

#[derive(Default)]
struct Module {
    /// What has happened, one line for each.
    seen: Vec<String>,
    dialog: Option<RequestId<Option<usize>>>,
    task: Option<RequestId<bool>>,
    words: Vec<RequestId<String>>,
    is_dragging: bool,
    is_modified: bool,
    /// A request that a thread works on.
    work: Option<(Reply<String>, Receiver<String>)>,
}

impl Module {
    fn see(&mut self, what: impl Into<String>) {
        self.seen.push(what.into());
    }
}

impl UiModule for Module {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        host.set_available_commands(panel_id, &[StandardCommand::Undo])
            .unwrap();
        host.set_panel(panel_id, "", self.is_modified).unwrap();
        let (is_down, pointer) =
            ui.input(|input| (input.pointer.any_down(), input.pointer.interact_pos()));
        let is_over = pointer.is_some_and(|pointer| SOURCE.contains(pointer));
        if is_down && is_over && !self.is_dragging {
            self.is_dragging = true;
            host.start_drag("One thing", &[item("a.b")]).unwrap();
            assert_eq!(host.start_drag("Two", &[]), Err(CallError::Busy));
        }
        if ui.input(|input| input.pointer.secondary_clicked()) {
            let shown = host.show_context_menu();
            self.see(format!("menu: {shown:?}"));
        }
        match host.drop_zone(TARGET, &["a.b"]) {
            DropZone::Empty => {}
            DropZone::Hovered => self.see("hovered"),
            DropZone::Dropped(items) => self.see(format!("dropped {}", items.len())),
        }
        CentralPanel::default().show(ui, |ui| ui.label(self.seen.join("\n")));
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        match command_id {
            "test.ask" => self.dialog = host.ask("Sure?", "Really?", &["Yes", "No"]).ok(),
            "test.select" => host.set_selection(&[item("a.b")]).unwrap(),
            "test.task" => {
                let task = host.start_task("Working", true).unwrap();
                host.update_task(task, "half", Some(0.5)).unwrap();
                host.set_status("Busy").unwrap();
                host.notify(NoticeLevel::Info, "It has begun").unwrap();
                self.task = Some(task);
            }
            "test.other" => {
                let results = ["peer.go", "test.task", "test.needy"].map(|id| host.run_command(id));
                self.see(format!("{results:?}"));
                assert_eq!(host.start_drag("Too late", &[]), Err(CallError::NotFound));
                assert_eq!(host.service_changed("peer.words"), Err(CallError::NotFound));
                host.service_changed("test.store").unwrap();
            }
            _ => self.see(command_id),
        }
    }

    fn answered(&mut self, answer: Answer, host: &Host) {
        if let Some(button) = self.dialog.and_then(|dialog| answer.to(dialog)) {
            self.see(format!("{button:?}"));
        }
        if let Some(task) = self.task
            && let Some(was_cancelled) = answer.to(task)
        {
            self.see(format!("cancelled: {was_cancelled:?}"));
            host.end_task(task).unwrap();
        }
        if let Some(words) = self.words.iter().find_map(|asked| answer.to(*asked)) {
            self.see(format!("{words:?}"));
        }
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        self.see(format!("selected {}", items.len()));
    }

    fn drag_ended(&mut self, accepted: bool, _host: &Host) {
        self.is_dragging = false;
        self.see(format!("drag ended: {accepted}"));
    }

    fn standard_command(&mut self, panel_id: &str, command: StandardCommand, _host: &Host) {
        self.see(format!("{command:?} in {panel_id}"));
    }

    fn save_panel(&mut self, _panel_id: &str, _host: &Host) -> Result<(), SaveError> {
        self.is_modified = false;
        Ok(())
    }

    fn panel_closed(&mut self, panel_id: &str, _host: &Host) {
        self.see(format!("closed {panel_id}"));
    }

    fn closing(&mut self, _host: &Host) {
        self.see("closing");
    }

    fn serve(&mut self, request: Request, host: &Host) {
        let caller = request.caller().to_owned();
        request
            .answer(own("who"), |()| Ok(caller))
            .answer(own("list"), |()| {
                // The selection of a module goes to the others only.
                host.set_selection(&[item("a.c")])
                    .map_err(ServiceError::new)?;
                Ok("list".to_owned())
            })
            .answer(own("fast"), |()| Ok("fast".to_owned()))
            .later(own("slow"), |(), reply| {
                let (sender, receiver) = mpsc::channel();
                let waker = host.waker();
                self.work = Some((reply, receiver));
                thread::spawn(move || {
                    sender.send("done".to_owned()).unwrap();
                    waker.wake();
                });
            });
    }

    fn woken(&mut self, _host: &Host) {
        if let Some((reply, receiver)) = self.work.take() {
            reply.send(receiver.try_recv().map_err(ServiceError::new));
        }
    }
}

fn item(kind: &str) -> SelectionItem {
    SelectionItem {
        kind: kind.to_owned(),
        data: vec![1],
    }
}

fn harness() -> Harness<Module> {
    let mut test = Harness::new(MANIFEST);
    assert_eq!(test.panel(MAIN).text(), "");
    test
}

fn fails(step: impl FnOnce()) -> bool {
    catch_unwind(AssertUnwindSafe(step)).is_err()
}

#[rstest]
#[case::button(DialogChoice::Button(1), "Ok(Some(1))")]
#[case::closed(DialogChoice::Nothing, "Ok(None)")]
#[case::not_possible(DialogChoice::NotShown("no window".into()), "Err(ServiceError(\"no window\"))")]
fn answer_dialog____each_choice____is_told_to_the_module(
    #[case] choice: DialogChoice,
    #[case] expected: &str,
) {
    let mut test = harness();

    test.command("test.ask");
    let dialog = test.dialog().unwrap();
    test.answer_dialog(choice);

    assert_eq!(dialog.title, "Sure?");
    assert!(
        matches!(&dialog.content, DialogContent::Question { buttons, .. } if buttons.len() == 2)
    );
    assert!(test.panel(MAIN).shows(expected));
    assert!(test.dialog().is_none());
}

#[test]
fn cancel_task____by_the_user____is_told_to_the_module() {
    let mut test = harness();

    test.command("test.task");
    let task = test.tasks().remove(0);
    let notice = test.notices().remove(0);
    test.cancel_task(task.id);

    assert_eq!((task.text.as_str(), task.progress), ("half", Some(0.5)));
    assert_eq!(notice.text, "It has begun");
    assert_eq!(test.status().as_deref(), Some("Busy"));
    assert!(test.panel(MAIN).shows("cancelled: Ok(true)"));
    // The module has ended it.
    assert!(test.tasks().is_empty());
}

#[test]
fn run_command____of_others_and_own____is_what_the_shell_would_say() {
    let mut test = harness();

    test.command("test.other");
    let refused = "[Err(NotFound), Err(Busy), Err(NotSelected)]";
    assert!(test.panel(MAIN).shows(refused));
    assert!(test.take_commands().is_empty());
    assert_eq!(test.take_changes(), ["test.store"]);

    test.allow_command("peer.go");
    test.command("test.other");
    assert!(test.panel(MAIN).shows("[Ok(()), Err(Busy)"));
    assert_eq!(test.take_commands(), ["peer.go"]);
}

#[test]
fn select____in_another_module____is_told_and_enables_commands() {
    let mut test = harness();
    assert!(fails(|| test.command("test.needy")));

    test.select(&[item("a.b")]);
    test.command("test.needy");

    assert!(test.panel(MAIN).shows("selected 1\ntest.needy"));
}

#[test]
fn call____own_service____answers_and_can_select() {
    let mut test = harness();

    let answer = test.call(own("list"), &());

    assert_eq!(answer, Ok("list".to_owned()));
    assert_eq!(test.selection(), [item("a.c")]);
    // It is not told about its own selection.
    assert_eq!(test.panel(MAIN).text(), "");
    assert!(fails(|| drop(test.call(peer("list"), &String::new()))));
}

/// As in the shell, where the caller would have to wait.
#[test]
fn call____method_that_takes_time____is_refused() {
    let mut test = harness();

    let answer = test.call(own("slow"), &());

    let reason = answer.unwrap_err().to_string();
    assert!(reason.ends_with("can only be requested"), "{reason}");
}

/// The stand-in can take its time, like a module that has a thread for the answer.
#[test]
fn serve____stand_in_answers_later____goes_on_waiting() {
    let mut test = harness();
    let kept = Rc::new(RefCell::new(Vec::new()));
    let replies = Rc::clone(&kept);
    test.serve("peer.words", move |request| {
        request.later(peer("one"), |_, reply| replies.borrow_mut().push(reply));
    });
    let asked = test.host.request_service(peer("one"), &String::new());
    test.module.words.push(asked.unwrap());
    test.settle();
    assert_eq!(test.panel(MAIN).text(), "");
    assert!(test.requests().is_empty());

    kept.borrow_mut().remove(0).send(Ok("at last".to_owned()));
    test.settle();

    assert_eq!(test.panel(MAIN).text(), "Ok(\"at last\")");
}

#[test]
fn set_caller____call_or_request____comes_from_that_module() {
    let mut test = harness();

    let before = test.call(own("who"), &());
    test.set_caller("other.module");
    let called = test.call(own("who"), &());
    let asked = test.request(own("who"), &());

    assert_eq!(before, Ok("test".to_owned()));
    assert_eq!(called, Ok("other.module".to_owned()));
    assert_eq!(test.take_answer(asked), Some(called));
}

#[test]
fn request____answered_by_a_thread____arrives() {
    let mut test = harness();

    let slow = test.request(own("slow"), &());
    let fast = test.request(own("fast"), &());
    assert_eq!(test.take_answer(fast), Some(Ok("fast".to_owned())));

    let mut answer = None;
    test.wait_until(|test| {
        answer = test.take_answer(slow);
        answer.is_some()
    });
    assert_eq!(answer, Some(Ok("done".to_owned())));
}

#[test]
fn drag____out_of_the_panel____is_what_the_module_offers() {
    let mut test = harness();
    let mut panel = test.panel(MAIN);

    let dragged = panel.drag_at(SOURCE.center(), pos2(150.0, 300.0)).unwrap();

    assert_eq!(
        (dragged.label.as_str(), dragged.accepted),
        ("One thing", false)
    );
    assert_eq!(dragged.items, [item("a.b")]);
    assert_eq!(panel.text(), "drag ended: false");
}

#[test]
fn drag____to_the_same_panel____is_dropped_there() {
    let mut test = harness();
    let mut panel = test.panel(MAIN);

    let dragged = panel.drag_at(SOURCE.center(), TARGET.center()).unwrap();

    assert!(dragged.accepted);
    assert!(panel.shows("hovered\ndropped 1\ndrag ended: true"));
    assert!(panel.drag_at(TARGET.center(), TARGET.center()).is_none());
}

#[test]
fn drop_at____place_and_kind____decide_who_accepts() {
    let mut test = harness();
    let mut panel = test.panel(MAIN);

    assert!(!panel.drop_at(TARGET.center(), &[item("a.c")]));
    assert!(!panel.drop_at(SOURCE.center(), &[item("a.b")]));
    assert_eq!(panel.text(), "");
    assert!(panel.drop_at(TARGET.center(), &[item("a.b"), item("a.c")]));

    assert!(panel.shows("dropped 2"));
}

#[test]
fn standard_command____offered_or_not____runs_only_then() {
    let mut test = harness();
    let mut panel = test.panel(MAIN);

    panel.standard_command(StandardCommand::Undo);

    assert!(panel.shows("Undo in test.main"));
    assert!(fails(|| panel.standard_command(StandardCommand::Find)));
}

#[test]
fn close____panel_or_copy____tells_only_about_the_copy() {
    let mut test = harness();

    test.panel("test.copy#1").close();
    test.panel(MAIN).close();
    assert!(!test.is_open(MAIN) && !test.is_open("test.copy#1"));
    test.closing();

    assert_eq!(test.panel(MAIN).text(), "closed test.copy#1\nclosing");
}

#[test]
fn save____modified_panel____is_not_modified_any_more() {
    let module = Module {
        is_modified: true,
        ..Module::default()
    };
    let mut test = Harness::with_module(module, MANIFEST);
    let mut panel = test.panel(MAIN);
    assert!(panel.is_modified());

    panel.save().unwrap();

    assert!(!panel.is_modified());
}

#[test]
fn requests____without_a_stand_in____wait_for_the_test() {
    let mut test = harness();
    for (name, words) in [("one", "1"), ("two", "2")] {
        let asked = test.host.request_service(peer(name), &words.to_owned());
        test.module.words.push(asked.unwrap());
    }
    test.settle();

    let requests = test.requests();
    test.answer(&requests[1], &"b".to_owned());
    test.refuse(&requests[0], "no");

    assert_eq!(requests[1].read(peer("two")), "2");
    assert!(fails(|| drop(requests[1].read(peer("one")))));
    let shown = test.panel(MAIN).text();
    assert_eq!(shown, "Ok(\"b\")\nErr(ServiceError(\"no\"))");
    assert!(test.requests().is_empty());
}

#[test]
fn new____service_of_the_shell_in_another_version____is_refused() {
    let manifest = MANIFEST.replace(
        "\"shell.status\", \"version\": \"^1.0\"",
        "\"shell.status\", \"version\": \"^2.0\"",
    );

    assert!(fails(|| drop(Harness::<Module>::new(&manifest))));
}

#[test]
fn right_click____own_selection____opens_a_menu_to_choose_from() {
    let mut test = harness();
    test.panel(MAIN).right_click_at(pos2(400.0, 300.0));
    assert!(test.panel(MAIN).shows("menu: Err(NotSelected)"));
    assert_eq!(test.menu(), None);
    test.command("test.select");

    test.panel(MAIN).right_click_at(pos2(400.0, 300.0));
    assert!(test.panel(MAIN).shows("menu: Ok(())"));
    assert_eq!(test.menu().unwrap(), ["test.needy", "test.ask"]);
    test.choose("test.ask");

    assert_eq!(test.menu(), None);
    assert_eq!(test.dialog().unwrap().title, "Sure?");
}

#[test]
fn menu____open____closes_without_a_choice() {
    let mut test = harness();
    test.command("test.select");
    let right_click = |test: &mut Harness<Module>| {
        test.panel(MAIN).right_click_at(pos2(400.0, 300.0));
        assert!(test.menu().is_some());
    };

    right_click(&mut test);
    test.close_menu();
    assert_eq!(test.menu(), None);

    right_click(&mut test);
    test.panel(MAIN).click_at(pos2(400.0, 300.0));
    assert_eq!(test.menu(), None);

    right_click(&mut test);
    test.select(&[item("a.b")]);
    assert_eq!(test.menu(), None);
}

#[rstest]
#[case::nothing_open(false, "no menu is open")]
#[case::not_in_it(
    true,
    r#"there is no "test.task" in the menu, but ["test.needy", "test.ask"]"#
)]
fn choose____not_possible____is_refused(#[case] is_open: bool, #[case] expected: &str) {
    let mut test = harness();
    if is_open {
        test.command("test.select");
        test.panel(MAIN).right_click_at(pos2(400.0, 300.0));
    }

    let failure = failure(|| test.choose("test.task"));

    assert!(failure.contains(expected), "{failure}");
}

#[test]
fn type_text____menu_is_open____is_refused() {
    let mut test = harness();
    test.command("test.select");
    test.panel(MAIN).right_click_at(pos2(400.0, 300.0));

    let failure = failure(|| test.panel(MAIN).type_text("a"));

    assert!(
        failure.contains("the menu has the keyboard focus"),
        "{failure}"
    );
}
