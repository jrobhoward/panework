use std::error::Error;

use bytes::BytesMut;
use historian_data::{SECOND, Time};
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, accepts, to_sql_checked};

/// The start of 2000, from which Postgres counts microseconds.
const ORIGIN: Time = 946_684_800 * SECOND;

/// A time as Postgres sends it. The type of the standard library panics if one does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp(pub(crate) Time);

impl<'a> FromSql<'a> for Stamp {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        let time = i64::from_be_bytes(raw.try_into()?);
        Ok(Self(time.saturating_add(ORIGIN)))
    }

    accepts!(TIMESTAMPTZ);
}

impl ToSql for Stamp {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        // Not as far as the highest and the lowest number, which stand for infinity.
        let time = self.0.saturating_sub(ORIGIN).clamp(FIRST, LAST);
        out.extend_from_slice(&time.to_be_bytes());
        Ok(IsNull::No)
    }

    accepts!(TIMESTAMPTZ);
    to_sql_checked!();
}

const DAY: Time = 24 * 3600 * SECOND;
/// Postgres has times from 4713 BC to the year 294276. These are a bit nearer, so that a day more or less is possible.
const FIRST: Time = -2_451_000 * DAY;
const LAST: Time = 106_700_000 * DAY;

#[cfg(test)]
#[path = "time_tests.rs"]
mod time_tests;
