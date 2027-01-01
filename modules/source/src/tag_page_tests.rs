//! The page alone, in a module that only notes what it wants.
#![allow(non_snake_case)]

use std::sync::Arc;

use historian_data::Message as _;
use modshell_sdk::egui::Modifiers;
use modshell_sdk::testing::{Harness, TestPanel};
use modshell_sdk::{Host, UiModule};
use parking_lot::Mutex;

use super::*;

const PAGE: &str = "test.tag";
const MANIFEST: &str = r#"{ "manifest_version": 1, "id": "test", "version": "1.0.0", "abi": 1,
    "contributes": { "commands": [{ "id": "test.refuse", "title": "R" }, { "id": "test.save", "title": "S" }],
        "properties": [{ "id": "test.tag", "kind": "historian.tag", "title": "Tag" }] } }"#;

struct Module {
    page: TagPage,
    access: Access,
    log: Arc<Mutex<Log>>,
}

/// What the page wanted, and what has become of the answers.
#[derive(Default)]
struct Log {
    wishes: Vec<Wish>,
    outcomes: Vec<Outcome>,
}

/// Not used, but a module has to have it.
impl Default for Module {
    fn default() -> Self {
        Self {
            page: TagPage::default(),
            access: Access::Calculated,
            log: Arc::default(),
        }
    }
}

impl UiModule for Module {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, _host: &Host) {
        let wish = self.page.show(ui, self.access);
        self.log.lock().wishes.extend(wish);
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        let wishes = self.page.select(items);
        self.log.lock().wishes.extend(wishes);
    }

    /// Answers everything that the page wanted.
    fn command(&mut self, command_id: &str, _host: &Host) {
        let mut log = self.log.lock();
        for (number, wish) in (100..).zip(mem::take(&mut log.wishes)) {
            let Wish::Save(name, change) = wish else {
                continue;
            };
            self.page.saving(number, name, change);
            let answer = if command_id == "test.save" {
                Ok(Vec::new())
            } else {
                Err("no right".to_owned())
            };
            log.outcomes.extend(self.page.hear(number, &answer));
        }
    }
}

fn tag(name: &str, unit: &str, description: &str) -> Tag {
    Tag {
        name: name.to_owned(),
        unit: unit.to_owned(),
        description: description.to_owned(),
    }
}

fn selected(names: &[&str]) -> Vec<SelectionItem> {
    let items = names.iter().map(|name| SelectionItem {
        kind: TAG.to_owned(),
        data: name.as_bytes().to_vec(),
    });
    items.collect()
}

/// A page that knows two tags.
fn page() -> TagPage {
    let mut page = TagPage::default();
    assert!(page.needs_tags());
    page.asked(1);
    let tags = vec![
        tag("Tank/Level", "%", "How full it is"),
        tag("Tank/Pressure", "", ""),
    ];
    assert_eq!(
        page.hear(1, &Ok(TagList { tags }.encode())),
        Some(Outcome::Nothing)
    );
    assert!(!page.needs_tags());
    page
}

/// With that page, and the first tag selected.
fn harness(access: Access) -> (Harness<Module>, Arc<Mutex<Log>>) {
    let log = Arc::<Mutex<Log>>::default();
    let module = Module {
        page: page(),
        access,
        log: Arc::clone(&log),
    };
    let mut test = Harness::with_module(module, MANIFEST);
    test.select(&selected(&["Tank/Level"]));
    (test, log)
}

/// Replaces the text in a field, which keeps the keyboard.
fn enter(page: &mut TestPanel<'_, Module>, field: &str, text: &str) {
    page.click(field);
    page.press_key(Key::A, Modifiers::COMMAND);
    page.type_text(text);
}

fn save(name: &str, unit: Option<&str>, description: Option<&str>) -> Wish {
    let change = Change {
        unit: unit.map(str::to_owned),
        description: description.map(str::to_owned),
    };
    Wish::Save(name.to_owned(), change)
}

#[test]
fn page____can_not_be_changed____says_why() {
    let (mut test, _) = harness(Access::Calculated);
    let page = test.panel(PAGE);
    assert!(page.shows("Tank/Level") && page.shows("How full it is"));
    assert!(page.shows("the plant is made up"));

    let (mut test, log) = harness(Access::Forbidden);
    test.panel(PAGE).click("Options…");

    assert_eq!(log.lock().wishes, [Wish::ShowOptions]);
}

#[test]
fn page____enter____saves_only_what_is_different() {
    let (mut test, log) = harness(Access::Allowed);
    let mut page = test.panel(PAGE);

    enter(&mut page, "Unit", " bar ");
    assert!(log.lock().wishes.is_empty());
    test.panel(PAGE).press_key(Key::Enter, Modifiers::NONE);

    assert_eq!(log.lock().wishes, [save("Tank/Level", Some("bar"), None)]);
}

#[test]
fn page____next_field____saves_the_one_before() {
    let (mut test, log) = harness(Access::Allowed);
    let mut page = test.panel(PAGE);

    enter(&mut page, "Unit", "x");
    page.press_key(Key::Backspace, Modifiers::NONE);
    page.press_key(Key::Tab, Modifiers::NONE);
    page.type_text("x");

    assert_eq!(log.lock().wishes, [save("Tank/Level", Some(""), None)]);
}

#[test]
fn page____same_text_again____saves_nothing() {
    let (mut test, log) = harness(Access::Allowed);
    let mut page = test.panel(PAGE);

    enter(&mut page, "Unit", "m");
    enter(&mut page, "Unit", "%");
    page.press_key(Key::Enter, Modifiers::NONE);
    enter(&mut page, "Unit", "m");
    page.press_key(Key::Escape, Modifiers::NONE);

    assert!(page.widget("Unit").rect.is_positive());
    assert!(page.shows("%"));
    assert!(log.lock().wishes.is_empty());
}

#[test]
fn page____other_tag_is_selected____saves_for_the_one_before() {
    let (mut test, log) = harness(Access::Allowed);
    enter(&mut test.panel(PAGE), "Unit", "bar");

    test.select(&selected(&["Tank/Pressure"]));

    assert_eq!(log.lock().wishes, [save("Tank/Level", Some("bar"), None)]);
    assert!(!test.panel(PAGE).shows("bar"));
    test.command("test.save");
    assert_eq!(log.lock().outcomes, [Outcome::Changed]);
    test.select(&selected(&["Tank/Level"]));
    assert!(test.panel(PAGE).shows("bar"));
    assert!(log.lock().wishes.is_empty());
}

#[test]
fn page____nothing_selected_any_more____saves_all_the_same() {
    let (mut test, log) = harness(Access::Allowed);
    enter(&mut test.panel(PAGE), "Description", "Level");

    test.select(&[]);

    assert_eq!(log.lock().wishes, [save("Tank/Level", None, Some("Level"))]);
    assert!(test.panel(PAGE).shows("No tag is selected."));
}

#[test]
fn page____refused____keeps_what_was_typed() {
    let (mut test, log) = harness(Access::Allowed);
    let mut page = test.panel(PAGE);
    enter(&mut page, "Unit", "bar");
    page.press_key(Key::Enter, Modifiers::NONE);

    test.command("test.refuse");

    let mut page = test.panel(PAGE);
    assert!(page.shows("Not saved: no right.") && page.shows("bar"));
    page.click("Try again");
    assert_eq!(log.lock().wishes, [save("Tank/Level", Some("bar"), None)]);
    test.command("test.refuse");
    // It does not try again by itself. The user is told once, in case there was no time to read it.
    test.select(&selected(&["Tank/Pressure"]));
    let text = "The properties of Tank/Level are not saved: no right";
    let told = mem::take(&mut log.lock().wishes);
    assert_eq!(told, [Wish::Tell(text.to_owned())]);
    test.select(&selected(&["Tank/Level"]));
    test.select(&selected(&["Tank/Pressure"]));
    test.select(&selected(&["Tank/Level"]));
    assert!(test.panel(PAGE).shows("Not saved: no right."));
    assert!(log.lock().wishes.is_empty());
    test.panel(PAGE).click("Discard");
    assert!(test.panel(PAGE).shows("%") && !test.panel(PAGE).shows("Not saved"));
    assert!(log.lock().wishes.is_empty());
}

#[test]
fn page____refused_after_another_was_selected____user_hears_of_it() {
    let (mut test, log) = harness(Access::Allowed);
    enter(&mut test.panel(PAGE), "Unit", "bar");
    test.select(&selected(&["Tank/Pressure"]));

    test.command("test.refuse");

    let expected = "The properties of Tank/Level are not saved: no right";
    assert_eq!(log.lock().outcomes, [Outcome::Refused(expected.to_owned())]);
    assert!(!test.panel(PAGE).shows("Not saved"));
}

#[test]
fn page____several_or_unknown_tags____have_no_fields() {
    let (mut test, _) = harness(Access::Allowed);

    test.select(&selected(&["Tank/Level", "Tank/Pressure"]));
    assert!(test.panel(PAGE).shows("2 tags are selected."));
    test.select(&selected(&["Tank/Temperature"]));
    assert!(test.panel(PAGE).shows("There is no such tag."));

    assert!(!test.panel(PAGE).shows("Unit"));
}

#[test]
fn select____not_a_name____is_ignored() {
    let mut page = TagPage::default();

    let wishes = page.select(&[SelectionItem {
        kind: TAG.to_owned(),
        data: vec![0xff, 0xfe],
    }]);

    assert!(wishes.is_empty() && page.selected.is_empty());
}

#[test]
fn hear____tags_can_not_be_read____says_so_and_tries_again_if_wanted() {
    let mut page = TagPage::default();
    page.asked(7);

    assert_eq!(page.hear(6, &Ok(Vec::new())), None);
    assert_eq!(page.hear(7, &Ok(vec![1, 2, 3])), Some(Outcome::Nothing));

    assert!(matches!(page.tags, Some(Err(_))));
    assert!(!page.needs_tags());
    page.expect_others();
    assert!(page.needs_tags());
}

#[test]
fn interrupt____something_on_its_way____is_not_lost() {
    let mut page = page();
    page.select(&selected(&["Tank/Level"]));
    let change = Change {
        unit: Some("bar".to_owned()),
        description: Some("old".to_owned()),
    };
    page.saving(5, "Tank/Level".to_owned(), change);
    // This was typed after the other one was sent.
    let typed = page.typed.entry("Tank/Level".to_owned()).or_default();
    typed.change.description = Some("new".to_owned());

    let outcomes = page.interrupt("it has failed");

    assert_eq!(outcomes, [Outcome::Nothing]);
    let typed = &page.typed["Tank/Level"];
    assert_eq!(typed.change.unit.as_deref(), Some("bar"));
    assert_eq!(typed.change.description.as_deref(), Some("new"));
    assert!(page.needs_tags());
}
