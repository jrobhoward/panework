#![allow(non_snake_case)]

use std::sync::mpsc::{self, Receiver};

use historian_data::TagList;

use super::*;
use crate::settings::{Origin, Settings as All};
use crate::worker::Worker;

/// A worker, and what it has to say.
pub(super) struct Fixture {
    pub(super) worker: Worker,
    woken: Receiver<()>,
}

impl Fixture {
    pub(super) fn new(port: u16, database: &str) -> Self {
        let mut settings = All {
            origin: Origin::Postgres,
            ..All::default()
        };
        settings.postgres.host = "127.0.0.1".to_owned();
        settings.postgres.port = port;
        settings.postgres.database = database.to_owned();
        let (wake, woken) = mpsc::channel();
        let worker = Worker::new(&settings, move || {
            let _ = wake.send(());
        });
        Self { worker, woken }
    }

    pub(super) fn next(&self) -> News {
        loop {
            if let Some(news) = self.worker.next().unwrap() {
                return news;
            }
            self.woken.recv_timeout(Duration::from_secs(10)).unwrap();
        }
    }

    pub(super) fn next_connection(&self) -> Connection {
        match self.next() {
            News::Connection(connection) => connection,
            News::Answer(number, _) => panic!("answer {number} came first"),
        }
    }

    pub(super) fn ask_for_tags(&self) -> Result<TagList, String> {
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
    let fixture = Fixture::new(1, "historian");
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
