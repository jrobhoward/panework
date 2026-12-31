//! Fills an empty database with made-up values, for trials and measurements: ten tags with a value each second.
//!
//! ```bash
//! createdb historian
//! cargo run --release --example fill -- "host=/var/run/postgresql dbname=historian" 14
//! ```
//!
//! The first argument says where the database is, and the second how many days until now it gets. With `follow` as a
//! third one, it goes on after that, and adds the new values each second until it is stopped.
#![forbid(unsafe_code)]

use std::env;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};
use historian_postgres::SCHEMA;
use tokio::time::{MissedTickBehavior, interval};
use tokio_postgres::{Client, NoTls};

const USAGE: &str = "usage: fill <connection> <days> [follow]
such as: fill \"host=/var/run/postgresql dbname=historian\" 14";
/// How many seconds of values one command writes.
const PORTION: i64 = 6 * 3600;
/// Commands at the same time.
const WRITERS: usize = 4;

const FILL: &str = include_str!("fill.sql");
const TAGS: [(&str, &str, &str); 10] = [
    ("Trial/Boiler/Temperature", "°C", "Water at the outlet"),
    ("Trial/Boiler/Pressure", "bar", "Steam drum"),
    ("Trial/Boiler/Water level", "%", "Steam drum"),
    ("Trial/Pump A/Speed", "rpm", "Motor shaft"),
    ("Trial/Pump B/Speed", "rpm", "Motor shaft"),
    ("Trial/Tank/Level", "%", ""),
    ("Trial/Tank/Temperature", "°C", "In the middle"),
    ("Trial/Weather/Temperature", "°C", "On the roof"),
    ("Trial/Weather/Humidity", "%", "On the roof"),
    ("Trial/Weather/Pressure", "hPa", "On the roof"),
];

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (connection, days, follow) = match &args[..] {
        [connection, days] => (connection, days, false),
        [connection, days, last] if last == "follow" => (connection, days, true),
        _ => bail!(USAGE),
    };
    let days: i64 = days.parse().context("the number of days is no number")?;
    ensure!(
        (1..=3650).contains(&days),
        "between 1 and 3650 days are possible"
    );

    let client = connect(connection).await?;
    let query = "SELECT to_regnamespace('historian') IS NOT NULL";
    let has_tables: bool = client.query_one(query, &[]).await?.get(0);
    ensure!(
        !has_tables,
        "the database has a schema \"historian\" already, and it is left as it is. An empty database is needed"
    );
    client.batch_execute(SCHEMA).await?;
    for (name, unit, description) in TAGS {
        let insert = "INSERT INTO historian.tag (name, unit, description) VALUES ($1, $2, $3)";
        client
            .execute(insert, &[&name, &unit, &description])
            .await?;
    }

    let end = now()?;
    let start = end - days * 24 * 3600;
    let began = Instant::now();
    fill(connection, start, end).await?;
    // So that charts are read from the index alone, and the server knows how many values there are.
    client
        .batch_execute("VACUUM ANALYZE historian.value")
        .await?;
    client
        .batch_execute("VACUUM ANALYZE historian.value_minute")
        .await?;
    let count = (end - start) * i64::try_from(TAGS.len())?;
    println!("{count} values in {:.0} s", began.elapsed().as_secs_f64());

    if follow {
        println!("adding new values each second, until it is stopped with Ctrl+C");
        go_on(&client, end).await?;
    }
    Ok(())
}

async fn connect(connection: &str) -> Result<Client> {
    let connected = tokio_postgres::connect(connection, NoTls).await;
    let (client, connection) = connected.context("could not connect")?;
    // Its errors show up in what the client does.
    tokio::spawn(connection);
    Ok(client)
}

/// Writes all values from `start` to `end`, with several connections.
async fn fill(connection: &str, start: i64, end: i64) -> Result<()> {
    let mut writers = Vec::new();
    for number in 0..WRITERS {
        let client = connect(connection).await?;
        writers.push(tokio::spawn(async move {
            let fill = client.prepare(FILL).await?;
            let portions = (start..end).step_by(usize::try_from(PORTION)?);
            for from in portions.skip(number).step_by(WRITERS) {
                let to = end.min(from + PORTION);
                client.execute(&fill, &[&from, &to]).await?;
            }
            anyhow::Ok(())
        }));
    }
    for writer in writers {
        writer.await??;
    }
    Ok(())
}

/// Adds what is missing until now, again and again.
async fn go_on(client: &Client, mut written: i64) -> Result<()> {
    let fill = client.prepare(FILL).await?;
    let mut ticks = interval(Duration::from_secs(1));
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let now = now()?;
        if now > written {
            client.execute(&fill, &[&written, &now]).await?;
            written = now;
        }
    }
}

/// Seconds since the start of 1970.
fn now() -> Result<i64> {
    let since = SystemTime::now().duration_since(UNIX_EPOCH)?;
    Ok(i64::try_from(since.as_secs())?)
}
