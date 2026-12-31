//! With a real server, by way of its socket.
#![allow(non_snake_case)]

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use std::{env, process, thread};

use historian_data::{Message as _, Values, ValuesRequest};

use super::postgres_tests::Fixture;
use crate::worker::{Connection, News, Subject};

/// Stands between the worker and the server, so that a test can cut the connection without stopping the server.
struct Gate {
    port: u16,
    listener: Option<thread::JoinHandle<()>>,
    streams: Receiver<TcpStream>,
    stop: mpsc::Sender<()>,
}

impl Gate {
    /// Opens a port, or one of its own choice for 0.
    fn open(port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (stop, stopped) = mpsc::channel();
        let (sender, streams) = mpsc::channel();
        let listener = thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.try_recv().is_ok() {
                    return;
                }
                let stream = stream.unwrap();
                sender.send(stream.try_clone().unwrap()).unwrap();
                forward(stream);
            }
        });
        Self {
            port,
            listener: Some(listener),
            streams,
            stop,
        }
    }

    /// Cuts all connections, and refuses new ones.
    fn close(mut self) -> u16 {
        self.stop.send(()).unwrap();
        TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        self.listener.take().unwrap().join().unwrap();
        for stream in self.streams.try_iter() {
            // It may be closed already.
            let _ = stream.shutdown(Shutdown::Both);
        }
        self.port
    }
}

fn server_socket() -> String {
    let directory = env::var("PGHOST").unwrap_or_else(|_| "/var/run/postgresql".to_owned());
    let port = env::var("PGPORT").unwrap_or_else(|_| "5432".to_owned());
    format!("{directory}/.s.PGSQL.{port}")
}

fn forward(client: TcpStream) {
    let server = UnixStream::connect(server_socket()).unwrap();
    let mut both = (client.try_clone().unwrap(), server.try_clone().unwrap());
    thread::spawn(move || copy(&mut both.0, &mut both.1));
    let (mut client, mut server) = (client, server);
    thread::spawn(move || {
        copy(&mut server, &mut client);
        let _ = client.shutdown(Shutdown::Both);
    });
}

fn copy(from: &mut impl Read, to: &mut impl Write) {
    // It ends with an error if one side is closed.
    let _ = io::copy(from, to);
}

/// Deletes the database at the end of a test.
struct Database(String);

impl Database {
    fn new(commands: &str) -> Self {
        let name = format!("modshell_test_source_{}", process::id());
        run(Command::new("createdb").arg(&name));
        let database = Self(name);
        let psql = |arg: &str, value: &str| {
            let mut command = Command::new("psql");
            command.args(["-q", "-v", "ON_ERROR_STOP=1", "-d", &database.0, arg, value]);
            run(&mut command);
        };
        psql("-c", historian_postgres::SCHEMA);
        psql("-c", commands);
        database
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        run(Command::new("dropdb").args(["--force", &self.0]));
    }
}

fn run(command: &mut Command) {
    let status = command.status().unwrap();
    assert!(
        status.success() || thread::panicking(),
        "{command:?} has failed"
    );
}

#[test]
#[ignore = "needs a Postgres server, see docs/POSTGRES.md"]
fn serve____connection_is_cut____comes_back_without_help() {
    let database = Database::new(
        "INSERT INTO historian.tag (name, unit) VALUES ('Tank/Level', '%');
        INSERT INTO historian.value SELECT id, to_timestamp(5), 1.5 FROM historian.tag;",
    );
    let gate = Gate::open(0);
    let fixture = Fixture::new(gate.port, &database.0);
    assert_eq!(fixture.next_connection(), Connection::Connecting);
    assert_eq!(fixture.next_connection(), Connection::Connected);
    assert_eq!(fixture.ask_for_tags().unwrap().tags[0].name, "Tank/Level");

    // Nobody asks anything, and the loss is noticed all the same.
    let port = gate.close();
    let lost = fixture.next_connection();
    assert!(
        matches!(
            lost,
            Connection::Missing {
                tries_again: true,
                ..
            }
        ),
        "{lost:?}"
    );
    let start = Instant::now();
    assert!(fixture.ask_for_tags().is_err());
    assert!(start.elapsed() < Duration::from_millis(500));

    let gate = Gate::open(port);
    while fixture.next_connection() != Connection::Connected {}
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
    assert_eq!(
        Values::decode(&values).unwrap().series[0]
            .as_ref()
            .unwrap()
            .low,
        [1.5]
    );
    drop(fixture);
    gate.close();
}
