//! Most of these start a Postgres server of their own. `docs/POSTGRES.md` says how to run them.
#![allow(non_snake_case)]

use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;

use historian_data::{Message, Parts, SECOND, Series, Time, ValuesRequest};
use historian_postgres::{ReadError, Reader, SCHEMA, Settings};
use postgres_testing::{Server, USER};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use tempfile::{NamedTempFile, TempDir};
use tokio_postgres::{Client, Config, NoTls};

const DAY: Time = 24 * 3600 * SECOND;

type Samples = Vec<(Time, Option<f64>)>;

/// A server with a database that has the tables of the historian.
struct Database {
    settings: Settings,
    client: Client,
    /// Dropped last, which stops it.
    _server: Server,
}

impl Database {
    async fn new() -> Self {
        let server = Server::start();
        let settings = settings_of(&server);
        let mut config = Config::new();
        config
            .host(&settings.host)
            .port(settings.port)
            .user(&settings.user)
            .dbname(&settings.database);
        let (client, connection) = config.connect(NoTls).await.unwrap();
        tokio::spawn(connection);
        client.batch_execute(SCHEMA).await.unwrap();
        Self {
            settings,
            client,
            _server: server,
        }
    }
}

/// The database that every server has.
fn settings_of(server: &Server) -> Settings {
    let mut settings = Settings::default();
    settings.host = "127.0.0.1".to_owned();
    settings.port = server.port();
    settings.database = "postgres".to_owned();
    settings.user = USER.to_owned();
    settings
}

async fn add_tag(client: &Client, name: &str, unit: &str, samples: &Samples) {
    let row = client
        .query_one(
            "INSERT INTO historian.tag (name, unit) VALUES ($1, $2) RETURNING id",
            &[&name, &unit],
        )
        .await
        .unwrap();
    let id: i32 = row.get(0);
    // In several commands, so that some minutes are written twice.
    for some in samples.chunks(1000) {
        let times: Vec<Time> = some.iter().map(|(time, _)| *time).collect();
        let values: Vec<Option<f64>> = some.iter().map(|(_, value)| *value).collect();
        client
            .execute(
                "INSERT INTO historian.value (tag_id, time, value)
                SELECT $1, timestamptz 'epoch' + micros * interval '1 microsecond', value
                FROM unnest($2::bigint[], $3::float8[]) AS new (micros, value)",
                &[&id, &times, &values],
            )
            .await
            .unwrap();
    }
}

/// Values at irregular times around the start of 1970, with gaps.
fn irregular(count: usize, seed: u64) -> Samples {
    let mut state = seed;
    let mut random = move |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % below
    };
    let mut time = -DAY;
    let mut samples = Samples::new();
    for number in 0..count {
        time += 1 + i64::try_from(random(20_000_000)).unwrap();
        // Three hours without values, some single ones missing, and otherwise two decimals.
        let is_gap = (3000..3600).contains(&number) || random(50) == 0;
        let value = random(100_000) as f64 / 100.0 - 300.0;
        samples.push((time, (!is_gap).then_some(value)));
    }
    samples
}

/// The same as the database should answer, in a slow way that is easy to understand.
fn expected(samples: &Samples, unit: &str, range: &Range<Time>, points: u32) -> Series {
    let points = usize::try_from(points).unwrap();
    let inside: Vec<_> = samples
        .iter()
        .filter(|(time, _)| range.contains(time))
        .collect();
    let is_reduced = inside.len() > points;
    let parts = Parts::new(range.start, range.end, points);
    let mut found: BTreeMap<Time, Vec<Option<f64>>> = BTreeMap::new();
    for (time, value) in inside {
        let start = if is_reduced {
            parts.start(*time)
        } else {
            *time
        };
        found.entry(start).or_default().push(*value);
    }
    let before = samples.iter().rev().find(|(time, _)| *time < range.start);
    let after = samples.iter().find(|(time, _)| *time >= range.end);
    for (time, value) in before.into_iter().chain(after) {
        found.insert(*time, vec![*value]);
    }
    let mut series = Series {
        unit: unit.to_owned(),
        is_reduced,
        ..Series::default()
    };
    for (time, values) in found {
        let values = || values.iter().flatten().copied();
        series.times.push(time);
        series.low.push(values().fold(f64::NAN, f64::min));
        series.high.push(values().fold(f64::NAN, f64::max));
    }
    series
}

/// NaN is not equal to itself, but a gap is the same as another one.
fn assert_same(actual: &Series, expected: &Series, what: &str) {
    let bits = |values: &[f64]| {
        values
            .iter()
            .map(|value| value.to_bits())
            .collect::<Vec<_>>()
    };
    assert_eq!(actual.unit, expected.unit, "{what}");
    assert_eq!(actual.is_reduced, expected.is_reduced, "{what}");
    assert_eq!(actual.times, expected.times, "{what}");
    assert_eq!(bits(&actual.low), bits(&expected.low), "{what}");
    assert_eq!(bits(&actual.high), bits(&expected.high), "{what}");
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn values____many_ranges____are_the_same_as_calculated_slowly() {
    let database = Database::new().await;
    let dense = irregular(20_000, 1);
    let sparse: Samples = irregular(20_000, 2).into_iter().step_by(997).collect();
    add_tag(&database.client, "Dense", "°C", &dense).await;
    add_tag(&database.client, "Sparse", "", &sparse).await;
    let reader = Reader::connect(&database.settings, None).await.unwrap();
    let tags = ["Sparse", "Missing", "Dense", "Sparse"]
        .map(str::to_owned)
        .to_vec();
    let ranges = [
        // All of it, before it, after it, and a range without any value.
        -2 * DAY..3 * DAY,
        -3 * DAY..-2 * DAY,
        5 * DAY..6 * DAY,
        dense[50].0 + 1..dense[51].0,
        // Up to and from a value: the first belongs to the range, the last does not.
        dense[100].0..dense[200].0,
        // Around the start of 1970, from and to odd times, and with whole minutes.
        -12_345_678_901..9_876_543_210,
        -3600 * SECOND..3600 * SECOND,
        -3601 * SECOND..60 * SECOND,
        DAY / 2 + 7..DAY / 2 + 40 * SECOND,
    ];
    for range in ranges {
        for points in [1, 2, 3, 10, 100, 1000, 50_000] {
            let request = ValuesRequest {
                tags: tags.clone(),
                from: range.start,
                to: range.end,
                points,
            };

            let values = reader.values(&request).await.unwrap();

            let what = format!("{range:?} with {points} points");
            assert_eq!(values.series.len(), 4, "{what}");
            let [first, missing, dense_values, again] = &values.series[..] else {
                unreachable!()
            };
            assert_eq!(*missing, None, "{what}");
            let sparse = expected(&sparse, "", &range, points);
            assert_same(first.as_ref().unwrap(), &sparse, &what);
            assert_same(again.as_ref().unwrap(), &sparse, &what);
            let dense = expected(&dense, "°C", &range, points);
            assert_same(dense_values.as_ref().unwrap(), &dense, &what);
            assert_eq!(values.check(), Ok(()), "{what}");
        }
    }
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn values____changed_or_deleted____long_ranges_follow() {
    let database = Database::new().await;
    let mut samples: Samples = irregular(2000, 3);
    add_tag(&database.client, "Tag", "", &samples).await;
    let reader = Reader::connect(&database.settings, None).await.unwrap();
    let range = samples[0].0..samples[1999].0 + 1;
    let highest = samples
        .iter()
        .filter_map(|(_, value)| *value)
        .fold(f64::NAN, f64::max);

    // The highest one becomes the lowest, and all values of some minutes go away.
    let changes = format!(
        "UPDATE historian.value SET value = -1000 WHERE value = {highest};
        DELETE FROM historian.value WHERE time >= '1969-12-31 05:00:10Z' AND time < '1969-12-31 05:10:20Z';"
    );
    database.client.batch_execute(&changes).await.unwrap();
    for (_, value) in &mut samples {
        *value = value.map(|value| if value == highest { -1000.0 } else { value });
    }
    let start = -DAY + 5 * 3600 * SECOND;
    let deleted = start + 10 * SECOND..start + 620 * SECOND;
    samples.retain(|(time, _)| !deleted.contains(time));
    assert!(samples.len() < 2000);

    for points in [20, 150] {
        let tags = vec!["Tag".to_owned()];
        let request = ValuesRequest {
            tags,
            from: range.start,
            to: range.end,
            points,
        };
        let values = reader.values(&request).await.unwrap();
        let expected = expected(&samples, "", &range, points);
        assert_same(
            values.series[0].as_ref().unwrap(),
            &expected,
            &points.to_string(),
        );
    }
    database
        .client
        .batch_execute("TRUNCATE historian.value")
        .await
        .unwrap();
    let rows = database
        .client
        .query("SELECT FROM historian.value_minute", &[])
        .await
        .unwrap();
    assert_eq!(rows.len(), 0);
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn tags____several____are_sorted_as_others_expect() {
    let database = Database::new().await;
    for name in ["b", "Ä", "B/x", "a b", "B", "a/b"] {
        add_tag(&database.client, name, "bar", &Samples::new()).await;
    }
    let reader = Reader::connect(&database.settings, None).await.unwrap();

    let tags = reader.tags().await.unwrap();

    // Otherwise the other modules would refuse the list.
    assert_eq!(tags.check(), Ok(()));
    assert_eq!(tags.tags.len(), 6);
    assert_eq!(tags.tags[0].unit, "bar");
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn connect____something_wrong____says_what() {
    let server = Server::with_password("right", "");
    let connect = async |settings: &Settings, password: Option<&str>| {
        Reader::connect(settings, password).await.unwrap_err()
    };
    let settings = settings_of(&server);

    let error = connect(&settings, Some("right")).await;
    assert_eq!(error, ReadError::NoTables);
    assert!(error.can_pass());

    for password in [None, Some("wrong")] {
        let error = connect(&settings, password).await;
        assert!(matches!(error, ReadError::Login(_)), "{error}");
        assert!(!error.can_pass());
    }

    let mut other = settings.clone();
    other.database = "missing".to_owned();
    let error = connect(&other, Some("right")).await;
    assert!(
        matches!(&error, ReadError::Refused(reason) if reason.contains("does not exist")),
        "{error}"
    );

    server.stop();
    let error = connect(&settings, Some("right")).await;
    assert!(matches!(error, ReadError::Connection(_)), "{error}");
    assert!(error.can_pass() && !error.is_connected());
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn lost____server_ends_the_connection____says_so() {
    let database = Database::new().await;
    let mut reader = Reader::connect(&database.settings, None).await.unwrap();
    let end = "SELECT pg_terminate_backend(pid) FROM pg_stat_activity
        WHERE datname = current_database() AND application_name = 'historian'";
    database.client.batch_execute(end).await.unwrap();

    let error = reader.lost().await;

    assert!(matches!(error, ReadError::Connection(_)), "{error}");
    assert!(!reader.tags().await.unwrap_err().is_connected());
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn connect____encrypted____only_if_the_certificate_is_valid() {
    let key = || KeyPair::generate().unwrap();
    let mut authority = CertificateParams::default();
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let authority = CertifiedIssuer::self_signed(authority, key()).unwrap();
    let server_key = key();
    let certificate = CertificateParams::new(["127.0.0.1".to_owned()]).unwrap();
    let certificate = certificate.signed_by(&server_key, &authority).unwrap();
    let server = Server::with_certificate(&certificate.pem(), &server_key.serialize_pem());
    server.run_sql("postgres", SCHEMA);
    let dir = TempDir::new().unwrap();
    let file = |name: &str, contents: &str| {
        let path = dir.path().join(name);
        fs::write(&path, contents).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let mut settings = settings_of(&server);
    settings.encrypted = true;
    settings.certificates = file("authority.pem", &authority.pem());

    let reader = Reader::connect(&settings, None).await.unwrap();
    assert_eq!(reader.tags().await.unwrap().tags.len(), 0);

    // The server refuses this. So the connection above is encrypted.
    let mut open = settings.clone();
    open.encrypted = false;
    // Only the system's certificates count here, and none of them has signed this one.
    let mut unknown = settings.clone();
    unknown.certificates.clear();
    // The certificate is not for this name.
    let mut other_name = settings.clone();
    other_name.host = "localhost".to_owned();
    for (settings, expected) in [
        (open, "no encryption"),
        (unknown, "UnknownIssuer"),
        (other_name, "not valid for name"),
    ] {
        let error = Reader::connect(&settings, None).await.unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }

    for contents in ["", "no certificate", "-----BEGIN CERTIFICATE-----\nAAAA"] {
        settings.certificates = file("wrong.pem", contents);
        let error = Reader::connect(&settings, None).await.unwrap_err();
        assert!(matches!(error, ReadError::Certificates(_)), "{error}");
    }
}

/// As Debian and Ubuntu set up their servers.
#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn connect____certificate_signed_by_itself____is_trusted_if_it_is_in_the_file() {
    let key = KeyPair::generate().unwrap();
    let certificate = CertificateParams::new(["127.0.0.1".to_owned()]).unwrap();
    let certificate = certificate.self_signed(&key).unwrap().pem();
    let server = Server::with_certificate(&certificate, &key.serialize_pem());
    server.run_sql("postgres", SCHEMA);
    let file = NamedTempFile::new().unwrap();
    fs::write(file.path(), certificate).unwrap();
    let mut settings = settings_of(&server);
    settings.encrypted = true;
    settings.certificates = file.path().to_str().unwrap().to_owned();

    let reader = Reader::connect(&settings, None).await;

    assert!(reader.is_ok(), "{reader:?}");
}

/// The clock of this test jumps ahead when there is nothing else to do.
#[tokio::test(start_paused = true)]
async fn connect____server_says_nothing____gives_up() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut settings = Settings::default();
    settings.host = "127.0.0.1".to_owned();
    settings.port = server.local_addr().unwrap().port();

    let error = Reader::connect(&settings, None).await.unwrap_err();

    assert_eq!(error, ReadError::TooSlow);
    assert!(error.can_pass() && !error.is_connected());
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn describe____one_field____changes_only_that_of_this_tag() {
    let database = Database::new().await;
    add_tag(&database.client, "Tank/Level", "%", &vec![(0, Some(1.0))]).await;
    add_tag(&database.client, "Tank/Pressure", "", &vec![(0, Some(2.0))]).await;
    let mut reader = Reader::connect(&database.settings, None).await.unwrap();

    let unit = reader.describe("Tank/Pressure", Some("bar"), None).await;
    let text = "It's at the \"bottom\"; not at the top";
    let description = reader.describe("Tank/Pressure", None, Some(text)).await;
    let missing = reader.describe("Tank", Some("bar"), None).await;

    assert_eq!(
        [unit, description, missing],
        [Ok(true), Ok(true), Ok(false)]
    );
    let tags = reader.tags().await.unwrap().tags;
    let tags: Vec<_> = tags
        .iter()
        .map(|tag| {
            (
                tag.name.as_str(),
                tag.unit.as_str(),
                tag.description.as_str(),
            )
        })
        .collect();
    assert_eq!(
        tags,
        [("Tank/Level", "%", ""), ("Tank/Pressure", "bar", text)]
    );
}

#[tokio::test]
#[ignore = "needs the programs of Postgres, see docs/POSTGRES.md"]
async fn describe____user_has_no_right____says_so_until_it_is_given() {
    let database = Database::new().await;
    add_tag(&database.client, "Tank", "", &vec![(0, Some(1.0))]).await;
    let sql = "CREATE ROLE reader LOGIN;
        GRANT USAGE ON SCHEMA historian TO reader;
        GRANT SELECT ON ALL TABLES IN SCHEMA historian TO reader;";
    database.client.batch_execute(sql).await.unwrap();
    let mut settings = database.settings.clone();
    settings.user = "reader".to_owned();
    let mut reader = Reader::connect(&settings, None).await.unwrap();

    let refused = reader.describe("Tank", Some("m"), None).await.unwrap_err();

    assert_eq!(
        refused,
        ReadError::Refused("permission denied for table tag".to_owned())
    );
    // The connection can still be used.
    assert_eq!(reader.tags().await.unwrap().tags[0].unit, "");
    let sql = "GRANT UPDATE (unit, description) ON historian.tag TO reader;";
    database.client.batch_execute(sql).await.unwrap();
    assert_eq!(reader.describe("Tank", Some("m"), None).await, Ok(true));
    assert_eq!(reader.tags().await.unwrap().tags[0].unit, "m");
}
