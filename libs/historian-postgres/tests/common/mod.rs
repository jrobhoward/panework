//! A database for one test.

use std::env;
use std::panic::{AssertUnwindSafe, resume_unwind};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};

use futures_util::FutureExt as _;
use historian_postgres::{SCHEMA, Settings};
use tokio_postgres::{Client, Config, NoTls};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// What a test gets.
pub struct TestDatabase {
    pub settings: Settings,
    pub client: Client,
}

/// Where the server is: `PGHOST`, or the usual directory of the socket on Debian and Ubuntu.
fn host() -> String {
    env::var("PGHOST").unwrap_or_else(|_| "/var/run/postgresql".to_owned())
}

fn port() -> u16 {
    let port = env::var("PGPORT").ok();
    port.and_then(|port| port.parse().ok()).unwrap_or(5432)
}

async fn connect(database: &str) -> Client {
    let mut config = Config::new();
    config.host(host()).port(port()).dbname(database);
    let (client, connection) = config.connect(NoTls).await.unwrap();
    tokio::spawn(connection);
    client
}

/// Runs a test with an empty database of its own, and deletes that again, also if the test fails.
pub async fn with_empty_database(test: impl AsyncFnOnce(&TestDatabase)) {
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("modshell_test_{}_{number}", process::id());
    let server = connect("postgres").await;
    let create = format!("CREATE DATABASE {name}");
    server.batch_execute(&create).await.unwrap();
    let mut settings = Settings::default();
    settings.host = host();
    settings.port = port();
    settings.database.clone_from(&name);
    let database = TestDatabase {
        settings,
        client: connect(&name).await,
    };

    let result = AssertUnwindSafe(test(&database)).catch_unwind().await;

    let drop = format!("DROP DATABASE {name} WITH (FORCE)");
    server.batch_execute(&drop).await.unwrap();
    if let Err(panic) = result {
        resume_unwind(panic);
    }
}

/// The same with the tables of the historian.
pub async fn with_tables(test: impl AsyncFnOnce(&TestDatabase)) {
    with_empty_database(async |database| {
        database.client.batch_execute(SCHEMA).await.unwrap();
        test(database).await;
    })
    .await;
}
