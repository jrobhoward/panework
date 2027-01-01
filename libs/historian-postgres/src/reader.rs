use std::collections::HashMap;
use std::error::Error as _;
use std::time::Duration;

use futures_util::future::try_join;
use historian_data::{Parts, SECOND, Series, Tag, TagList, Time, Values, ValuesRequest};
use tokio::task::JoinHandle;
use tokio::time::error::Elapsed;
use tokio::time::timeout;
use tokio_postgres::config::SslMode;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Error, NoTls, Row, Statement};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::time::Stamp;
use crate::{ReadError, Settings};

const MINUTE: Time = 60 * SECOND;
/// How long connecting may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long an answer may take. The server gives up a bit earlier, see [`SETUP`], and then the connection stays usable.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(40);

/// The time ranges differ a lot, so a plan for all of them would be a bad one for most.
const SETUP: &str = "
    SET default_transaction_read_only = on;
    SET statement_timeout = '30s';
    SET plan_cache_mode = force_custom_plan;
";

const TAGS: &str = r#"SELECT name, unit, description FROM historian.tag ORDER BY name COLLATE "C""#;

/// The only command that changes something. NULL leaves a column as it is.
const DESCRIBE: &str = "
    UPDATE historian.tag SET unit = coalesce($2, unit), description = coalesce($3, description) WHERE name = $1
";

/// For each tag: whether there are more values than wanted, and the nearest values outside of the time range.
const OVERVIEW: &str = "
    SELECT tag.id, tag.name, tag.unit, inside.count, before.time, before.value, after.time, after.value
    FROM historian.tag
    CROSS JOIN LATERAL (
        SELECT count(*) FROM (
            SELECT FROM historian.value WHERE tag_id = tag.id AND time >= $2 AND time < $3 LIMIT $4
        ) AS first
    ) AS inside
    LEFT JOIN LATERAL (
        SELECT time, value FROM historian.value WHERE tag_id = tag.id AND time < $2 ORDER BY time DESC LIMIT 1
    ) AS before ON true
    LEFT JOIN LATERAL (
        SELECT time, value FROM historian.value WHERE tag_id = tag.id AND time >= $3 ORDER BY time LIMIT 1
    ) AS after ON true
    WHERE tag.name = ANY ($1)
";

/// All values.
const SINGLE: &str = "
    SELECT tag_id, time, value, value FROM historian.value
    WHERE tag_id = ANY ($1) AND time >= $2 AND time < $3
    ORDER BY tag_id, time
";

/// The lowest and the highest value of each part. It begins at a multiple of its length, or with the time range.
const REDUCED: &str = "
    SELECT tag_id, greatest(date_bin($4 * interval '1 microsecond', time, 'epoch'), $2) AS part, min(value), max(value)
    FROM historian.value
    WHERE tag_id = ANY ($1) AND time >= $2 AND time < $3
    GROUP BY tag_id, part
    ORDER BY tag_id, part
";

/// The same, by way of the table with minutes. $5 and $6 are the first and the last whole minute.
const REDUCED_MINUTES: &str = "
    SELECT tag_id, greatest(date_bin($4 * interval '1 microsecond', time, 'epoch'), $2) AS part, min(low), max(high)
    FROM (
        SELECT tag_id, minute AS time, low, high FROM historian.value_minute
            WHERE tag_id = ANY ($1) AND minute >= $5 AND minute < $6
        UNION ALL
        SELECT tag_id, time, value, value FROM historian.value
            WHERE tag_id = ANY ($1) AND time >= $2 AND time < $5
        UNION ALL
        SELECT tag_id, time, value, value FROM historian.value
            WHERE tag_id = ANY ($1) AND time >= $6 AND time < $3
    ) AS every
    GROUP BY tag_id, part
    ORDER BY tag_id, part
";

/// A connection to the database.
#[derive(Debug)]
pub struct Reader {
    client: Client,
    /// Passes on what goes through the connection. It ends when that is lost, or when `client` is dropped.
    connection: JoinHandle<Result<(), Error>>,
    tags: Statement,
    overview: Statement,
    single: Statement,
    reduced: Statement,
    reduced_minutes: Statement,
}

/// What the database has on a tag.
struct Found {
    unit: String,
    is_reduced: bool,
    before: Option<Point>,
    after: Option<Point>,
    inside: Vec<Point>,
}

/// One value or several. Low and high are NaN if nothing could be measured.
#[derive(Clone, Copy)]
struct Point {
    time: Time,
    low: f64,
    high: f64,
}

impl Reader {
    /// Connects to the database, and checks that the tables are there.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError`] if that is not possible, or takes longer than 15 seconds.
    pub async fn connect(settings: &Settings, password: Option<&str>) -> Result<Self, ReadError> {
        let mut config = settings.config(password)?;
        let encryption = settings.encryption()?;
        let connect = async {
            let (client, connection) = if let Some(encryption) = encryption {
                // Rather no connection than one that is not encrypted.
                config.ssl_mode(SslMode::Require);
                let encryption = MakeRustlsConnect::new(encryption);
                let (client, connection) = config.connect(encryption).await?;
                (client, tokio::spawn(connection))
            } else {
                config.ssl_mode(SslMode::Disable);
                let (client, connection) = config.connect(NoTls).await?;
                (client, tokio::spawn(connection))
            };
            client.batch_execute(SETUP).await?;
            Ok(Self {
                tags: client.prepare(TAGS).await?,
                overview: client.prepare(OVERVIEW).await?,
                single: client.prepare(SINGLE).await?,
                reduced: client.prepare(REDUCED).await?,
                reduced_minutes: client.prepare(REDUCED_MINUTES).await?,
                client,
                connection,
            })
        };
        timeout(CONNECT_TIMEOUT, connect)
            .await
            .unwrap_or(Err(ReadError::TooSlow))
    }

    /// Waits until the connection is lost, and returns why. It must not be called again after that.
    pub async fn lost(&mut self) -> ReadError {
        match (&mut self.connection).await {
            Ok(Err(error)) => match error.into() {
                ReadError::Refused(reason) => ReadError::Connection(reason),
                error => error,
            },
            Ok(Ok(())) | Err(_) => ReadError::Connection("it was closed".to_owned()),
        }
    }

    /// All tags, sorted by name.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError`] if the database does not answer or reports an error.
    pub async fn tags(&self) -> Result<TagList, ReadError> {
        let rows = self.in_time(self.client.query(&self.tags, &[])).await?;
        let tags = rows.iter().map(|row| {
            Ok(Tag {
                name: row.try_get(0)?,
                unit: row.try_get(1)?,
                description: row.try_get(2)?,
            })
        });
        Ok(TagList {
            tags: tags.collect::<Result<_, Error>>().map_err(unexpected)?,
        })
    }

    /// Values of some tags. The database reduces them.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError`] if the database does not answer or reports an error.
    pub async fn values(&self, request: &ValuesRequest) -> Result<Values, ReadError> {
        self.in_time(self.read_values(request)).await
    }

    /// Changes the unit and the description of a tag. `None` leaves one as it is. Returns whether there is such a tag.
    ///
    /// The user in the database needs the right for that, while everything else here only needs to read.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError`] if the database does not answer or reports an error, such as a missing right. Nothing has
    /// changed then, unless the connection was lost: that can also happen after the change.
    pub async fn describe(
        &mut self,
        tag: &str,
        unit: Option<&str>,
        description: Option<&str>,
    ) -> Result<bool, ReadError> {
        let client = &mut self.client;
        let change = async {
            // Everything else in this connection is read-only.
            let transaction = client.build_transaction().read_only(false).start().await?;
            let params: [&(dyn ToSql + Sync); 3] = [&tag, &unit, &description];
            let count = transaction.execute(DESCRIBE, &params).await?;
            transaction.commit().await?;
            Ok(count > 0)
        };
        let change = timeout(ANSWER_TIMEOUT, change).await;
        self.checked(change)
    }

    /// Gives up after a while, since a server can vanish without a word.
    async fn in_time<T>(
        &self,
        answer: impl Future<Output = Result<T, Error>>,
    ) -> Result<T, ReadError> {
        self.checked(timeout(ANSWER_TIMEOUT, answer).await)
    }

    fn checked<T>(&self, answer: Result<Result<T, Error>, Elapsed>) -> Result<T, ReadError> {
        match answer {
            Ok(Err(error)) if error.as_db_error().is_none() && !self.client.is_closed() => {
                Err(unexpected(error))
            }
            Ok(answer) => answer.map_err(ReadError::from),
            Err(_) => Err(ReadError::TooSlow),
        }
    }

    async fn read_values(&self, request: &ValuesRequest) -> Result<Values, Error> {
        let (from, to) = (Stamp(request.from), Stamp(request.to));
        // One more, to see whether there are more than wanted.
        let limit = i64::from(request.points) + 1;
        let params: [&(dyn ToSql + Sync); 4] = [&request.tags, &from, &to, &limit];
        let rows = self.client.query(&self.overview, &params).await?;
        let mut found = HashMap::new();
        let mut ids = HashMap::new();
        for row in rows {
            let id: i32 = row.try_get(0)?;
            let count: i64 = row.try_get(3)?;
            ids.insert(row.try_get::<_, String>(1)?, id);
            let entry = Found {
                unit: row.try_get(2)?,
                is_reduced: count >= limit,
                before: Point::nearest(&row, 4)?,
                after: Point::nearest(&row, 6)?,
                inside: Vec::new(),
            };
            found.insert(id, entry);
        }

        let ids_of = |is_reduced| {
            let entries = found
                .iter()
                .filter(|(_, entry)| entry.is_reduced == is_reduced);
            entries.map(|(id, _)| *id).collect::<Vec<i32>>()
        };
        let (single, reduced) = (ids_of(false), ids_of(true));
        let single = self.read_single(&single, from, to);
        let reduced = self.read_reduced(&reduced, request);
        // Both are sent at once, so this takes one round trip to the server.
        let (single, reduced) = try_join(single, reduced).await?;
        let has_one_part = parts(request).step().is_none();
        for row in single.iter().chain(&reduced) {
            let Some(entry) = found.get_mut(&row.try_get(0)?) else {
                continue;
            };
            let point = Point::new(row.try_get(1)?, row.try_get(2)?, row.try_get(3)?);
            match entry.inside.last_mut() {
                Some(last) if entry.is_reduced && has_one_part => last.add(point),
                _ => entry.inside.push(point),
            }
        }

        let series = request.tags.iter().map(|name| {
            let entry = found.get(ids.get(name)?)?;
            Some(entry.series())
        });
        Ok(Values {
            series: series.collect(),
        })
    }

    async fn read_single(&self, ids: &[i32], from: Stamp, to: Stamp) -> Result<Vec<Row>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.client.query(&self.single, &[&ids, &from, &to]).await
    }

    async fn read_reduced(&self, ids: &[i32], request: &ValuesRequest) -> Result<Vec<Row>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let (from, to) = (request.from, request.to);
        // If there is only one part, the caller puts together what arrives.
        let step = parts(request).step().unwrap_or(to - from);
        let length = step as f64;
        // The first and the last whole minute.
        let first = (from + MINUTE - 1).div_euclid(MINUTE) * MINUTE;
        let last = to.div_euclid(MINUTE) * MINUTE;
        let (from, to) = (Stamp(from), Stamp(to));
        if step % MINUTE == 0 && first < last {
            let (first, last) = (Stamp(first), Stamp(last));
            let params: [&(dyn ToSql + Sync); 6] = [&ids, &from, &to, &length, &first, &last];
            self.client.query(&self.reduced_minutes, &params).await
        } else {
            let params: [&(dyn ToSql + Sync); 4] = [&ids, &from, &to, &length];
            self.client.query(&self.reduced, &params).await
        }
    }
}

impl Found {
    fn series(&self) -> Series {
        let mut series = Series {
            unit: self.unit.clone(),
            is_reduced: self.is_reduced,
            ..Series::default()
        };
        for point in self.before.iter().chain(&self.inside).chain(&self.after) {
            series.times.push(point.time);
            series.low.push(point.low);
            series.high.push(point.high);
        }
        series
    }
}

impl Point {
    /// Infinity is not possible in the tables, but nobody can be sure of who has made them.
    fn new(time: Stamp, low: Option<f64>, high: Option<f64>) -> Self {
        let values = low.zip(high);
        let values = values.filter(|(low, high)| low.is_finite() && high.is_finite());
        let (low, high) = values.unwrap_or((f64::NAN, f64::NAN));
        Self {
            time: time.0,
            low,
            high,
        }
    }

    /// A time and a value in these two columns. The time is NULL if there is none.
    fn nearest(row: &Row, column: usize) -> Result<Option<Self>, Error> {
        let time: Option<Stamp> = row.try_get(column)?;
        let value = row.try_get(column + 1)?;
        Ok(time.map(|time| Self::new(time, value, value)))
    }

    /// Adds what comes later. The time stays.
    fn add(&mut self, other: Self) {
        // Takes the number if the other one is NaN.
        self.low = self.low.min(other.low);
        self.high = self.high.max(other.high);
    }
}

fn parts(request: &ValuesRequest) -> Parts {
    let points = usize::try_from(request.points).unwrap_or(1);
    Parts::new(request.from, request.to, points)
}

/// The connection works, but the answer is not what was expected.
fn unexpected(error: Error) -> ReadError {
    let cause = error.source().map(ToString::to_string);
    ReadError::Refused(cause.unwrap_or_else(|| error.to_string()))
}
