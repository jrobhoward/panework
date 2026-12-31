//! The service and the settings page, without the shell.
#![allow(non_snake_case)]

use std::sync::atomic::Ordering;

use historian_data::{SECOND, TagList, Values};
use modshell_sdk::egui::{Key, Modifiers};
use modshell_sdk::testing::{Harness, TestPanel};
use postgres_testing::{Server, USER};

use super::*;
use crate::keychain::keychain_tests::TestKeychain;

const DATABASE: &str = "A Postgres database";
const CALCULATED: &str = "A made-up plant. Its values are calculated";

/// With a keychain of its own. The one of the user is none of the tests' business.
fn with_keychain(keychain: Arc<TestKeychain>) -> Harness<Source> {
    Harness::with_module(Source::new(keychain), include_str!("../module.json"))
}

fn harness() -> Harness<Source> {
    with_keychain(Arc::default())
}

/// Asks the module, and waits for the answer.
fn ask(test: &mut Harness<Source>, method: &str, request: &[u8]) -> Result<Vec<u8>, ServiceError> {
    let id = test.request(SERVICE, method, request);
    let mut answer = None;
    test.wait_until(|test| {
        answer = test.take_answer(id);
        answer.is_some()
    });
    answer.unwrap()
}

fn tag_names(test: &mut Harness<Source>) -> Vec<String> {
    let tags = TagList::decode(&ask(test, TAGS, b"").unwrap()).unwrap();
    tags.tags.into_iter().map(|tag| tag.name).collect()
}

/// Replaces the text in a field.
fn enter(page: &mut TestPanel<'_, Source>, field: &str, text: &str) {
    page.click(field);
    page.press_key(Key::A, Modifiers::COMMAND);
    page.type_text(text);
}

/// Has the page connect to a database on this computer.
fn connect(test: &mut Harness<Source>, port: u16, password: &str) {
    let mut page = test.panel(PAGE);
    page.click(DATABASE);
    enter(&mut page, "Server", "127.0.0.1");
    // The field for a number takes text once it was clicked.
    enter(&mut page, "Port", &port.to_string());
    page.press_key(Key::Enter, Modifiers::NONE);
    enter(&mut page, "Database", "postgres");
    enter(&mut page, "User", USER);
    enter(&mut page, "Password", password);
    page.click("Connect");
}

#[test]
fn request____calculated_values____are_answered_by_the_thread() {
    let mut test = harness();
    let names = tag_names(&mut test);
    assert!(names.len() > 10);
    let request = ValuesRequest {
        tags: vec![names[0].clone(), "Missing".to_owned()],
        from: 0,
        to: 60 * SECOND,
        points: 10,
    };

    let values = ask(&mut test, VALUES, &request.encode()).unwrap();

    let values = Values::decode(&values).unwrap();
    assert!(values.series[0].is_some() && values.series[1].is_none());
}

#[test]
fn request____not_possible____is_refused_at_once() {
    let mut test = harness();

    let nonsense = test.request(SERVICE, VALUES, b"nonsense");
    let unknown = test.request(SERVICE, "delete", b"");

    assert!(test.take_answer(nonsense).unwrap().is_err());
    let error = test.take_answer(unknown).unwrap().unwrap_err();
    assert_eq!(error.to_string(), "no method historian.source/delete");
}

#[test]
fn page____database_is_chosen____counts_only_after_connect() {
    let mut test = harness();
    let before = test.save();

    let mut page = test.panel(PAGE);
    page.click(DATABASE);
    enter(&mut page, "Database", "plant");
    assert_eq!(test.save(), before);
    assert!(test.take_changes().is_empty());
    // Nobody listens on this port.
    connect(&mut test, 1, "secret");

    assert_ne!(test.save(), before);
    assert_eq!(test.take_changes(), [SERVICE]);
    let saved = String::from_utf8(test.save()).unwrap();
    assert!(!saved.contains("secret"), "{saved}");
}

#[test]
fn page____no_server____says_why_and_calculated_values_still_work() {
    let mut test = harness();

    connect(&mut test, 1, "");
    test.wait_until(|test| test.status().is_some());

    let status = test.status().unwrap();
    assert!(
        status.starts_with("Historian: No connection to the database:"),
        "{status}"
    );
    assert!(test.panel(PAGE).shows("Trying again."));
    assert!(ask(&mut test, TAGS, b"").is_err());

    test.panel(PAGE).click(CALCULATED);
    assert!(test.status().is_none());
    assert!(tag_names(&mut test).len() > 10);
}

#[test]
fn page____unencrypted_connection_to_another_computer____has_a_warning() {
    let mut test = harness();
    let mut page = test.panel(PAGE);
    page.click(DATABASE);
    let warning = "Without encryption, others in the network can read the values";
    assert!(!page.shows(warning));

    enter(&mut page, "Server", "db.example.com");
    if page.widget("Encrypted").on == Some(true) {
        page.click("Encrypted");
    }
    assert!(page.shows(warning));
    page.click("Encrypted");

    assert!(!page.shows(warning) && page.shows("Certificates"));
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn page____password_is_entered____connects_now_and_after_a_restart() {
    let server = Server::with_password("secret", "");
    server.run_sql("postgres", historian_postgres::SCHEMA);
    server.run_sql(
        "postgres",
        "INSERT INTO historian.tag (name, unit) VALUES ('Tank/Level', '%');",
    );
    let keychain = Arc::new(TestKeychain::default());
    let mut test = with_keychain(Arc::clone(&keychain));

    connect(&mut test, server.port(), "wrong");
    test.panel(PAGE).close();
    // Only the user can help, so the page comes back.
    test.wait_until(|test| test.is_open(PAGE));
    assert!(test.status().unwrap().contains("password"));
    enter(&mut test.panel(PAGE), "Password", "secret");
    test.panel(PAGE).click("Connect");
    test.wait_until(|test| test.panel(PAGE).shows("Connected."));
    assert_eq!(tag_names(&mut test), ["Tank/Level"]);
    let state = test.save();

    let mut test = with_keychain(Arc::clone(&keychain));
    test.restore(&state).unwrap();
    assert_eq!(tag_names(&mut test), ["Tank/Level"]);
    assert_eq!(keychain.passwords.lock().unwrap().len(), 1);
    assert!(keychain.reads.load(Ordering::Relaxed) > 0);
}
