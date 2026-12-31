# The historian on Postgres

The module `source` can read tags and values from a Postgres database. `libs/historian-postgres` has the tables and the
code that reads them. It needs Postgres 14 or later. Only version 18.7 was tried, on Linux.

## The tables

`libs/historian-postgres/src/schema.sql` creates them, in a Postgres schema named `historian`:

```bash
createdb historian
psql -d historian -f libs/historian-postgres/src/schema.sql
```

| Table | Column | |
|---|---|---|
| `tag` | `id` | A number that Postgres gives |
| | `name` | Unique. A path with `/` between the parts, such as `Plant/Boiler/Temperature` |
| | `unit` | Such as `°C`. Can be empty |
| | `description` | For the user. Can be empty |
| `value` | `tag_id`, `time` | Which tag, and when. A tag has one value at a time |
| | `value` | A number, or NULL if nothing could be measured. Infinity and NaN are refused |
| `value_minute` | `tag_id`, `minute` | Which tag, and the start of the minute in UTC |
| | `low`, `high` | The lowest and the highest value in that minute. NULL if nothing could be measured in all of it |

Who measures something adds rows to `tag` and `value`, and needs the right to write to all three tables. Nobody has to
think of `value_minute`: triggers keep it up to date, also if values are changed or deleted.

- **Gaps.** A chart draws a line from each value to the next one, however long ago that was. A row with NULL
  interrupts it. For long time ranges, that is only seen if a whole part of the chart has no value. So whoever measures
  should write NULL again and again while something fails, not only once.
- **Rights.** The module only reads, and asks the server to refuse anything else. A user who may only read is safer:

  ```sql
  GRANT USAGE ON SCHEMA historian TO reader;
  GRANT SELECT ON ALL TABLES IN SCHEMA historian TO reader;
  ```

## Made-up values for trials

This creates the tables in an empty database and fills them, with ten tags below `Trial` and a value for each second:

```bash
createdb historian
cd libs/historian-postgres
cargo run --release --example fill -- "host=/var/run/postgresql dbname=historian" 14
```

`14` is the number of days until now. That makes 12 million values and a database of 1.5 GB, and took 47 seconds on the
computer that `FINDINGS.md` describes. With `follow` at the end of the line, it goes on after that and adds new values
each second, until it is stopped with Ctrl+C. It leaves a database alone that has a schema `historian` already.
`dropdb historian` deletes the database with all values.

## In the shell

`Tools/Options…` has a page "Historian". There, "A Postgres database" and "Connect" switch from the calculated values to
those in a database. "Server" is a name or an address, or the directory of the server's socket on this computer, such as
`/var/run/postgresql`. Postgres on Debian and Ubuntu lets the user of the computer in without a password that way.

If the connection is lost, the status line says so, and the charts keep what they show. The module tries again after a
second, and then less and less often, up to every 30 seconds.

## How values are reduced

A chart asks for as many points as it can show. If a tag has more values in the time range, the database divides the
range into parts, and returns the lowest and the highest value of each. If the parts are a minute or longer, it reads
`value_minute` instead of `value`, apart from the incomplete minutes at both ends. The result is the same.

`cargo xtask measure <database>` measures how long a chart waits for new values. The database has to be filled as above,
and should have been filled just before. `FINDINGS.md` has results.

## Tests

The tests that need a server are skipped by `cargo test`, and it says so. This runs them:

```bash
cd libs/historian-postgres
cargo test --locked -- --include-ignored
```

They connect as the user of the computer, without a password, by way of the socket in `/var/run/postgresql`. `PGHOST`
and `PGPORT` choose another server. The user needs the right to create databases:

```bash
sudo -u postgres createuser --createdb "$USER"
```

Each test creates a database whose name begins with `modshell_test_`, and deletes it afterwards.
