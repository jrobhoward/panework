//! A Postgres server for one test. It needs the programs of Postgres, but no server that runs already, and no rights.
//!
//! `pg_config` has to be on the path, or the variable `PG_BINDIR` says where `initdb` and `pg_ctl` are. Tests that use
//! this are marked as ignored, so that `cargo test` also works without Postgres.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "only tests use this, and they should fail then"
)]

use std::env;
use std::fs;
use std::net::TcpListener;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use tempfile::TempDir;

/// The user of the database, who may do everything.
pub const USER: &str = "postgres";

/// A server on 127.0.0.1. It is stopped and deleted when this is dropped.
#[derive(Debug)]
pub struct Server {
    dir: TempDir,
    programs: PathBuf,
    port: u16,
    password: Option<String>,
}

impl Server {
    /// Starts a server that lets everybody in.
    #[must_use]
    pub fn start() -> Self {
        Self::new(None, "")
    }

    /// Starts a server that wants a password, with additional lines for its file `postgresql.conf`.
    #[must_use]
    pub fn with_password(password: &str, settings: &str) -> Self {
        Self::new(Some(password), settings)
    }

    /// Starts a server that lets everybody in, but only with encryption. It proves who it is with this certificate and
    /// key, both as PEM.
    #[must_use]
    pub fn with_certificate(certificate: &str, key: &str) -> Self {
        let server = Self::start();
        server.stop();
        let write = |name: &str, contents: &str| {
            let file = server.data().join(name);
            fs::write(&file, contents).unwrap();
            // The server refuses a key that others can read.
            #[cfg(unix)]
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        };
        write("server.crt", certificate);
        write("server.key", key);
        write("pg_hba.conf", "hostssl all all 127.0.0.1/32 trust\n");
        let settings = server.data().join("postgresql.auto.conf");
        let with_ssl = fs::read_to_string(&settings).unwrap() + "ssl = on\n";
        fs::write(settings, with_ssl).unwrap();
        server.go_on();
        server
    }

    fn new(password: Option<&str>, settings: &str) -> Self {
        let server = Self {
            dir: TempDir::new().unwrap(),
            programs: programs(),
            port: free_port(),
            password: password.map(str::to_owned),
        };
        let mut create = server.command("initdb");
        create.args(["--username", USER, "--encoding", "UTF8", "--no-sync"]);
        if let Some(password) = password {
            let file = server.dir.path().join("password");
            fs::write(&file, password).unwrap();
            create
                .args(["--auth", "scram-sha-256", "--pwfile"])
                .arg(file);
        } else {
            create.args(["--auth", "trust"]);
        }
        run(create.arg("--pgdata").arg(server.data()));
        // Without a socket, this is the same on all systems.
        let settings = format!(
            "port = {}\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nfsync = off\n{settings}\n",
            server.port
        );
        let file = server.data().join("postgresql.auto.conf");
        fs::write(file, settings).unwrap();
        server.go_on();
        server
    }

    /// The port on which it listens.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Stops the server without a word to those who are connected, as if it had crashed.
    pub fn stop(&self) {
        run(self.control("stop").args(["--mode", "immediate"]));
    }

    /// Starts it again on the same port.
    pub fn go_on(&self) {
        let log = self.dir.path().join("log");
        let mut start = self.control("start");
        let has_started = has_worked(start.arg("--log").arg(&log));
        if !has_started {
            let log = fs::read_to_string(log).unwrap_or_default();
            panic!("the server on port {} has not started:\n{log}", self.port);
        }
    }

    /// Runs SQL in a database.
    pub fn run_sql(&self, database: &str, sql: &str) {
        let mut command = self.command("psql");
        command.args(["--quiet", "--no-psqlrc", "--set", "ON_ERROR_STOP=1"]);
        command.args(["--host", "127.0.0.1", "--username", USER]);
        command.args(["--port", &self.port.to_string(), "--dbname", database]);
        if let Some(password) = &self.password {
            command.env("PGPASSWORD", password);
        }
        run(command.args(["--command", sql]));
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn command(&self, program: &str) -> Command {
        Command::new(self.programs.join(program))
    }

    fn control(&self, action: &str) -> Command {
        let mut command = self.command("pg_ctl");
        command.args([action, "--wait", "--silent", "--pgdata"]);
        command.arg(self.data());
        command
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // It may have been stopped already.
        let mut stop = self.control("stop");
        let stop = stop.args(["--mode", "immediate"]).stderr(Stdio::null());
        let _ = stop.status();
    }
}

fn programs() -> PathBuf {
    if let Some(directory) = env::var_os("PG_BINDIR") {
        return directory.into();
    }
    let output = Command::new("pg_config").arg("--bindir").output();
    let output =
        output.expect("the tests need the programs of Postgres, and pg_config was not found");
    let directory = String::from_utf8(output.stdout).unwrap();
    directory.trim_end().into()
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn run(command: &mut Command) {
    let has_worked = has_worked(command);
    assert!(has_worked || thread::panicking(), "{command:?} has failed");
}

fn has_worked(command: &mut Command) -> bool {
    // The server inherits what `pg_ctl` has. A pipe would never be closed.
    let status = command.stdin(Stdio::null()).stdout(Stdio::null()).status();
    status.unwrap().success()
}
