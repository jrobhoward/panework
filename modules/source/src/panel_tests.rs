//! The service and the settings page, without the shell.
#![allow(non_snake_case)]

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use historian_data::{AlarmState, SECOND, TagList, Time, Values};
use modshell_sdk::egui::{Key, Modifiers};
use modshell_sdk::testing::{Harness, TestPanel};
use postgres_testing::{Server, USER};

use super::*;
use crate::bulkhead::bulkhead_tests::{TAG, TestNode};
use crate::keychain::keychain_tests::TestKeychain;

const DATABASE: &str = "A Postgres database";
const NODE: &str = "Go on with current values from a node of bulkhead";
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
    ask_for(test, SERVICE, method, request)
}

fn ask_for(
    test: &mut Harness<Source>,
    service: &str,
    method: &str,
    request: &[u8],
) -> Result<Vec<u8>, ServiceError> {
    let id = test.request(service, method, request);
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

/// Has the page follow this node.
fn follow(test: &mut Harness<Source>, address: &str) {
    let mut page = test.panel(PAGE);
    if page.widget(NODE).on == Some(false) {
        page.click(NODE);
    }
    enter(&mut page, "Address", address);
    page.click("Connect to bulkhead");
}

#[test]
fn page____node_of_bulkhead____its_values_go_on_after_the_others() {
    let node = TestNode::new();
    let mut test = harness();
    let calculated = tag_names(&mut test).len();

    follow(&mut test, &node.address());
    // Like another module, this asks for the tags only when it is told of a change. There is one for the settings, and
    // one for the new tag, unless the node was quick enough for both to be the same.
    let mut told = BTreeSet::new();
    let mut names = Vec::new();
    test.wait_until(|test| {
        let changes = test.take_changes();
        if changes.contains(&SERVICE.to_owned()) {
            names = tag_names(test);
        }
        told.extend(changes);
        names.contains(&TAG.to_owned())
    });
    assert!(told.contains(ALARM_SERVICE));
    assert!(test.panel(PAGE).shows("Connected."));
    let request = ValuesRequest {
        tags: vec![names[0].clone(), TAG.to_owned()],
        from: 0,
        to: Time::from(i32::MAX) * SECOND,
        points: 1,
    };
    let values = Values::decode(&ask(&mut test, VALUES, &request.encode()).unwrap()).unwrap();

    assert_eq!(names.len(), calculated + 1);
    assert!(names.is_sorted());
    assert_eq!(values.series[1].as_ref().unwrap().low, [100.0]);

    // It is turned off without another click.
    test.panel(PAGE).click(NODE);
    assert_eq!(tag_names(&mut test).len(), calculated);
}

/// Something else has written the older values of the node to the database, under the same name.
#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn page____database_and_node____values_are_one_line() {
    let server = Server::with_password("secret", "");
    server.run_sql("postgres", historian_postgres::SCHEMA);
    let insert = format!(
        "INSERT INTO historian.tag (name, unit) VALUES ('{TAG}', 'bar');
        INSERT INTO historian.value (tag_id, time, value)
            SELECT id, now() - interval '1 minute', 90 FROM historian.tag;"
    );
    server.run_sql("postgres", &insert);
    let node = TestNode::new();
    let mut test = harness();
    connect(&mut test, server.port(), "secret");
    follow(&mut test, &node.address());
    let request = ValuesRequest {
        tags: vec![TAG.to_owned()],
        from: 0,
        to: Time::from(i32::MAX) * SECOND,
        points: 100,
    };
    let mut series = None;
    test.wait_until(|test| {
        // Fails until both connections are there.
        let answer = ask(test, VALUES, &request.encode()).ok();
        let values = answer.and_then(|answer| Values::decode(&answer).ok());
        series = values.and_then(|mut values| values.series.remove(0));
        series
            .as_ref()
            .is_some_and(|series| series.times.len() == 2)
    });

    let series = series.unwrap();
    assert_eq!(
        (series.unit.as_str(), &series.low[..]),
        ("bar", &[90.0, 100.0][..])
    );
    assert_eq!(tag_names(&mut test), [TAG]);
}

#[test]
fn page____node_is_not_there____says_why_and_the_rest_goes_on() {
    let mut test = harness();

    // Nobody listens on this port.
    follow(&mut test, "127.0.0.1:1");
    test.wait_until(|test| test.status().is_some());

    let status = test.status().unwrap();
    assert!(
        status.starts_with("bulkhead: The node can't be reached:"),
        "{status}"
    );
    assert!(test.panel(PAGE).shows("Trying again."));
    assert!(tag_names(&mut test).len() > 10);
    let state = test.save();

    let mut test = harness();
    test.restore(&state).unwrap();
    // It starts with the first request.
    tag_names(&mut test);
    test.wait_until(|test| test.status().is_some());
    assert_eq!(test.panel(PAGE).widget("Address").value, "127.0.0.1:1");
}

#[test]
fn alarms____of_the_node____can_be_acknowledged() {
    let node = TestNode::new();
    node.raise("pressure", "160");
    let mut test = harness();
    let error = ask_for(&mut test, ALARM_SERVICE, ALARMS, b"").unwrap_err();
    assert!(error.to_string().contains("names no node"), "{error}");

    follow(&mut test, &node.address());
    let states = |test: &mut Harness<Source>| {
        let list = ask_for(test, ALARM_SERVICE, ALARMS, b"").unwrap();
        let alarms = AlarmList::decode(&list).unwrap().alarms.into_iter();
        alarms.map(|alarm| alarm.state).collect::<Vec<_>>()
    };
    assert_eq!(states(&mut test), [AlarmState::Active]);
    test.take_changes();
    let answer = ask_for(&mut test, ALARM_SERVICE, ACKNOWLEDGE, b"pressure");
    assert_eq!(answer.unwrap(), b"");

    test.wait_until(|test| test.take_changes().contains(&ALARM_SERVICE.to_owned()));
    assert_eq!(states(&mut test), [AlarmState::Acknowledged]);
    let error = ask_for(&mut test, ALARM_SERVICE, ACKNOWLEDGE, b"other").unwrap_err();
    assert!(error.to_string().contains("no alarm other"), "{error}");

    // Whoever has seen them hears that they are gone.
    test.take_changes();
    test.panel(PAGE).click(NODE);
    assert!(test.take_changes().contains(&ALARM_SERVICE.to_owned()));
    assert!(ask_for(&mut test, ALARM_SERVICE, ALARMS, b"").is_err());
}

#[test]
fn alarms____node_is_away_for_a_while____tells_the_user_once_and_when_it_is_back() {
    let node = TestNode::new();
    let mut test = harness();
    follow(&mut test, &node.address());
    ask_for(&mut test, ALARM_SERVICE, ALARMS, b"").unwrap();
    assert!(test.notices().is_empty());

    for code in [502, 503] {
        test.take_changes();
        node.change(|state| state.refusal = Some((code, "the app has crashed".to_owned())));
        test.wait_until(|test| test.take_changes().contains(&ALARM_SERVICE.to_owned()));
    }
    node.change(|state| state.refusal = None);
    test.wait_until(|test| test.notices().len() == 2);

    let notices = test.notices();
    let texts: Vec<&str> = notices.iter().map(|notice| notice.text.as_str()).collect();
    let lost = "Alarms of bulkhead can't be seen at the moment: the node has answered 502: the app has crashed";
    assert_eq!(texts, [lost, "Alarms of bulkhead can be seen again."]);
}

#[test]
fn page____both_connections_are_missing____status_line_has_both() {
    let mut test = harness();

    follow(&mut test, "https://localhost");
    connect(&mut test, 1, "");
    let count =
        |test: &mut Harness<Source>| test.status().map_or(0, |text| text.matches(": ").count());
    test.wait_until(|test| count(test) >= 3);

    let status = test.status().unwrap();
    assert!(status.contains("Historian: No connection"), "{status}");
    let problem = "bulkhead: Encrypted connections are not possible yet.";
    assert!(status.ends_with(problem), "{status}");
}

#[test]
fn page____node_on_another_computer____has_a_warning() {
    let mut test = harness();
    let warning = "The connection is not encrypted";
    let mut page = test.panel(PAGE);

    page.click(NODE);
    assert!(!page.shows(warning));
    enter(&mut page, "Address", "plant-7:8080");

    assert!(page.shows(warning));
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

const DESCRIBE: &str = "Units and descriptions of tags can be changed";

fn select_tags(test: &mut Harness<Source>, names: &[&str]) {
    let items = names.iter().map(|name| SelectionItem {
        kind: historian_data::TAG.to_owned(),
        data: name.as_bytes().to_vec(),
    });
    test.select(&items.collect::<Vec<_>>());
}

#[test]
fn tag_page____calculated_tag____is_shown_and_can_not_be_changed() {
    let mut test = harness();
    let names = tag_names(&mut test);
    select_tags(&mut test, &[&names[0]]);
    assert_eq!(test.properties_pages(), [TAG_PAGE]);

    test.wait_until(|test| test.panel(TAG_PAGE).shows("Description"));

    let page = test.panel(TAG_PAGE);
    assert!(page.shows(&names[0]) && page.shows("the plant is made up"));
}

#[test]
fn tag_page____not_opened____does_not_look_for_a_database() {
    let mut test = harness();
    connect(&mut test, 1, "");
    let state = test.save();
    let mut test = harness();
    test.restore(&state).unwrap();

    select_tags(&mut test, &["Tank"]);
    test.pass(Duration::from_millis(300));
    assert_eq!(test.status(), None);

    test.panel(TAG_PAGE);
    test.wait_until(|test| test.panel(TAG_PAGE).shows("no connection to the database"));
}

#[test]
fn page____tags_can_be_changed____counts_at_once_and_is_saved() {
    let mut test = harness();
    connect(&mut test, 1, "");
    assert!(!test.save().is_empty());
    let mut page = test.panel(PAGE);
    enter(&mut page, "Database", "other");

    page.click(DESCRIBE);

    // What was typed for the connection does not count yet, and is still there.
    assert!(test.panel(PAGE).shows("other"));
    let state: serde_json::Value = serde_json::from_slice(&test.save()).unwrap();
    assert_eq!(state["settings"]["describe"], true);
    assert_eq!(state["settings"]["postgres"]["database"], "postgres");
    test.panel(PAGE).click(DESCRIBE);
    let state: serde_json::Value = serde_json::from_slice(&test.save()).unwrap();
    assert_eq!(state["settings"]["describe"], false);
}

/// Connected to a database with two tags, of which the first is selected, and with the page for it.
fn with_database(server: &Server, rights: &str) -> Harness<Source> {
    server.run_sql("postgres", historian_postgres::SCHEMA);
    server.run_sql(
        "postgres",
        "INSERT INTO historian.tag (name, unit) VALUES ('Tank/Level', '%'), ('Tank/Pressure', '');",
    );
    server.run_sql("postgres", rights);
    let mut test = harness();
    connect(&mut test, server.port(), "");
    test.wait_until(|test| test.panel(PAGE).shows("Connected."));
    select_tags(&mut test, &["Tank/Level"]);
    test.wait_until(|test| test.panel(TAG_PAGE).shows("Description"));
    test
}

fn units(test: &mut Harness<Source>) -> Vec<String> {
    let tags = TagList::decode(&ask(test, TAGS, b"").unwrap()).unwrap();
    tags.tags.into_iter().map(|tag| tag.unit).collect()
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn tag_page____unit_is_typed____others_hear_of_it_and_it_stays() {
    let server = Server::start();
    let mut test = with_database(&server, "");
    test.panel(TAG_PAGE).click("Options…");
    assert!(test.is_open(PAGE));
    test.panel(PAGE).click(DESCRIBE);
    test.take_changes();

    enter(&mut test.panel(TAG_PAGE), "Unit", "bar");
    // It is saved for the first one.
    select_tags(&mut test, &["Tank/Pressure"]);
    test.wait_until(|test| !test.take_changes().is_empty());

    assert_eq!(units(&mut test), ["bar", ""]);
    assert!(!test.panel(TAG_PAGE).shows("bar"));
    assert!(test.notices().is_empty());
    let state = test.save();
    let mut test = harness();
    test.restore(&state).unwrap();
    assert_eq!(units(&mut test), ["bar", ""]);
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn tag_page____user_may_only_read____says_why_it_is_not_saved() {
    let server = Server::start();
    // The user of the tests may do everything, so it gives up its own right.
    let rights = "ALTER DATABASE postgres SET role = 'pg_read_all_data';";
    let mut test = with_database(&server, rights);
    test.panel(PAGE).click(DESCRIBE);

    let mut page = test.panel(TAG_PAGE);
    enter(&mut page, "Unit", "bar");
    page.press_key(Key::Enter, Modifiers::NONE);
    test.wait_until(|test| test.panel(TAG_PAGE).shows("Not saved"));

    let text = test.panel(TAG_PAGE).text();
    assert!(text.contains("permission denied for table tag"), "{text}");
    assert_eq!(units(&mut test), ["%", ""]);
    // With another tag selected, the page can't say it.
    select_tags(&mut test, &["Tank/Pressure"]);
    enter(&mut test.panel(TAG_PAGE), "Description", "At the top");
    select_tags(&mut test, &[]);
    test.wait_until(|test| test.notices().len() == 2);
    for (notice, tag) in test.notices().iter().zip(["Tank/Level", "Tank/Pressure"]) {
        let expected = format!("The properties of {tag} are not saved: ");
        assert!(notice.text.starts_with(&expected), "{notice:?}");
    }
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn tag_page____tag_was_deleted____says_so() {
    let server = Server::start();
    let mut test = with_database(&server, "");
    test.panel(PAGE).click(DESCRIBE);
    server.run_sql("postgres", "DELETE FROM historian.tag;");

    let mut page = test.panel(TAG_PAGE);
    enter(&mut page, "Unit", "bar");
    page.press_key(Key::Enter, Modifiers::NONE);

    let problem = "Not saved: the database does not have this tag.";
    test.wait_until(|test| test.panel(TAG_PAGE).shows(problem));
}
