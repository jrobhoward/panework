#![allow(non_snake_case)]

use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

use historian_data::Message as _;
use historian_data::{TagList, Values, ValuesRequest};
use postgres_testing::{Server, USER};

use super::*;
use crate::keychain::keychain_tests::TestKeychain;
use crate::settings::{Origin, Settings as All};
use crate::worker::Worker;

const CONNECTED: Connection = Connection::Connected { problem: None };

/// A worker, and what it has to say.
struct Fixture {
    worker: Worker,
    woken: Receiver<()>,
}

impl Fixture {
    fn new(port: u16) -> Self {
        Self::with_password(port, None, &Arc::default())
    }

    /// `password` is one that the user has just entered.
    fn with_password(port: u16, password: Option<&str>, keychain: &Arc<TestKeychain>) -> Self {
        let mut settings = All {
            origin: Origin::Postgres,
            ..All::default()
        };
        settings.postgres.host = "127.0.0.1".to_owned();
        settings.postgres.port = port;
        settings.postgres.database = "postgres".to_owned();
        settings.postgres.user = USER.to_owned();
        let (wake, woken) = mpsc::channel();
        let (password, keychain) = (password.map(str::to_owned), Arc::clone(keychain));
        let worker = Worker::new(&settings, password, keychain, Arc::default(), move || {
            let _ = wake.send(());
        });
        Self { worker, woken }
    }

    fn next(&self) -> News {
        loop {
            if let Some(news) = self.worker.next().unwrap() {
                return news;
            }
            self.woken.recv_timeout(Duration::from_secs(10)).unwrap();
        }
    }

    fn next_connection(&self) -> Connection {
        match self.next() {
            News::Connection(connection) => connection,
            News::Answer(number, _) => panic!("answer {number} came first"),
        }
    }

    fn ask_for_tags(&self) -> Result<TagList, String> {
        self.worker.ask(1, Subject::Tags);
        match self.next() {
            News::Answer(1, answer) => answer.map(|bytes| TagList::decode(&bytes).unwrap()),
            other => panic!("{other:?} came first"),
        }
    }
}

#[test]
fn serve____no_server____whoever_asks_hears_why() {
    // Nobody listens on this port. The question comes before the first attempt is over, or just after it.
    let fixture = Fixture::new(1);
    fixture.worker.ask(5, Subject::Tags);

    assert_eq!(fixture.next_connection(), Connection::Connecting);
    let Connection::Missing {
        reason,
        tries_again,
    } = fixture.next_connection()
    else {
        panic!("there is a connection");
    };
    let News::Answer(5, Err(answer)) = fixture.next() else {
        panic!("there is no answer");
    };

    assert!(
        tries_again && reason.starts_with("no connection to the database: "),
        "{reason}"
    );
    assert_eq!(answer, reason);
    assert_eq!(fixture.ask_for_tags(), Err(reason));
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn serve____server_stops____comes_back_without_help() {
    let server = Server::start();
    server.run_sql("postgres", historian_postgres::SCHEMA);
    server.run_sql(
        "postgres",
        "INSERT INTO historian.tag (name, unit) VALUES ('Tank/Level', '%');
        INSERT INTO historian.value SELECT id, to_timestamp(5), 1.5 FROM historian.tag;",
    );
    let fixture = Fixture::new(server.port());
    assert_eq!(fixture.next_connection(), Connection::Connecting);
    assert_eq!(fixture.next_connection(), CONNECTED);
    let tags = fixture.ask_for_tags().unwrap().tags;
    assert_eq!(tags[0].name, "Tank/Level");

    // Nobody asks anything, and the loss is noticed all the same.
    server.stop();
    let lost = fixture.next_connection();
    let Connection::Missing { tries_again, .. } = lost else {
        panic!("{lost:?} came first");
    };
    assert!(tries_again);
    let start = Instant::now();
    assert!(fixture.ask_for_tags().is_err());
    assert!(start.elapsed() < Duration::from_millis(500));

    server.go_on();
    while fixture.next_connection() != CONNECTED {}
    let request = ValuesRequest {
        tags: vec!["Tank/Level".to_owned()],
        from: 0,
        to: 10_000_000,
        points: 10,
    };
    fixture.worker.ask(2, Subject::Values(request));
    let News::Answer(2, Ok(values)) = fixture.next() else {
        panic!("there are no values");
    };
    let values = Values::decode(&values).unwrap();
    assert_eq!(values.series[0].as_ref().unwrap().low, [1.5]);
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn serve____server_wants_a_password____is_kept_once_it_has_worked() {
    let server = Server::with_password("right", "");
    server.run_sql("postgres", historian_postgres::SCHEMA);
    let keychain = Arc::default();
    let connect = |password: Option<&str>, keychain: &Arc<TestKeychain>| {
        let fixture = Fixture::with_password(server.port(), password, keychain);
        assert_eq!(fixture.next_connection(), Connection::Connecting);
        fixture.next_connection()
    };
    let is_refused = |connection: &Connection| {
        let Connection::Missing {
            reason,
            tries_again,
        } = connection
        else {
            return false;
        };
        !tries_again && reason.starts_with("the database does not let this user in: ")
    };

    // There is none, and then a wrong one, which is forgotten.
    assert!(is_refused(&connect(None, &keychain)));
    assert!(is_refused(&connect(Some("wrong"), &keychain)));
    assert!(keychain.passwords.lock().unwrap().is_empty());
    // The right one is there the next time.
    assert_eq!(connect(Some("right"), &keychain), CONNECTED);
    while keychain.passwords.lock().unwrap().is_empty() {
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(connect(None, &keychain), CONNECTED);

    let locked = Arc::new(TestKeychain {
        is_locked: true,
        ..TestKeychain::default()
    });
    let refused = connect(None, &locked);
    assert!(is_refused(&refused) && refused.to_string().contains("it is locked"));
}

#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn serve____keychain_waits_for_the_user____answers_meanwhile() {
    let server = Server::with_password("right", "");
    server.run_sql("postgres", historian_postgres::SCHEMA);
    let keychain = Arc::new(TestKeychain {
        is_locked: true,
        ..TestKeychain::default()
    });
    let question = keychain.question.lock().unwrap();

    let fixture = Fixture::with_password(server.port(), Some("right"), &keychain);

    assert_eq!(fixture.next_connection(), Connection::Connecting);
    assert_eq!(fixture.next_connection(), CONNECTED);
    assert!(fixture.ask_for_tags().is_ok());
    // The user does not unlock it.
    drop(question);
    let problem = Some("it is locked".to_owned());
    assert_eq!(fixture.next_connection(), Connection::Connected { problem });
}

/// The user may have to unlock the keychain, so it is left alone if possible.
#[test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
fn serve____server_wants_no_password____keychain_is_not_asked() {
    let server = Server::start();
    server.run_sql("postgres", historian_postgres::SCHEMA);
    let keychain = Arc::default();

    let fixture = Fixture::with_password(server.port(), None, &keychain);

    assert_eq!(fixture.next_connection(), Connection::Connecting);
    assert_eq!(fixture.next_connection(), CONNECTED);
    assert_eq!(keychain.reads.load(Ordering::Relaxed), 0);
}
