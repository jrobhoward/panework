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

- **Units and descriptions.** They can be changed in the shell, which the next section describes. That is the only thing
  that the module writes, in a transaction of its own for each change. The user needs one more right for that:

  ```sql
  GRANT UPDATE (unit, description) ON historian.tag TO reader;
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

If the server wants a password, it has to be entered once. After it has worked, it is kept in the keychain of the
system: Keychain on macOS, Credential Manager on Windows, and what provides the Secret Service on Linux, such as
KWallet or GNOME Keyring. The system may ask to unlock it. Without a keychain, the password is needed again after each
start. It belongs to that user, server, port and database, and is not used for others. To remove it, use the program of
the system for its keychain. The entry is called "modshell historian". Charts do not wait until a new password is in
the keychain.

"Encrypted" is for servers on other computers. Then there is only a connection if the server has a valid certificate
for the name under "Server". It has to be signed by an authority that the system trusts, or by one in the PEM file
under "Certificates". A server with a certificate that it has signed itself can be used if that certificate is in the
file. The setting is not offered for a socket, since nobody else can listen there. Without encryption, others in the
network can read the values. Somebody who pretends to be the server can also ask for the password, and gets it.

If the connection is lost, the status line says so, and the charts keep what they show. The module tries again after a
second, and then less and less often, up to every 30 seconds.

`View/Properties` shows the unit and the description of the tag that is selected. They can be changed there if "Units
and descriptions of tags can be changed" is turned on, on the page "Historian". It is off at first. A new text is saved
with Enter, or when its field is left, also by selecting another tag. Escape brings the old one back. Charts show a new
unit at once. Other programs that are open see it when they next ask for values. If the database refuses the change, the
page says why and keeps the text. If another tag is selected by then, a notification says it.

## How values are reduced

A chart asks for as many points as it can show. If a tag has more values in the time range, the database divides the
range into parts, and returns the lowest and the highest value of each. If the parts are a minute or longer, it reads
`value_minute` instead of `value`, apart from the incomplete minutes at both ends. The result is the same.

`cargo xtask measure <database>` measures how long a chart waits for new values. The database has to be filled as above,
and should have been filled just before. `FINDINGS.md` has results.

## Tests

Some tests need the programs of Postgres. `cargo test` skips them, and says so. This runs them too, in
`libs/historian-postgres` and in `modules/source`:

```bash
cargo test --locked -- --include-ignored --skip system_keychain
```

Each of these tests starts a server of its own on 127.0.0.1, and deletes it afterwards. A server that runs already is
not touched, and no rights are needed. `pg_config` has to be on the path, or `PG_BINDIR` says where `initdb` and
`pg_ctl` are, such as `/usr/lib/postgresql/18/bin`.

The test `system_keychain` in `modules/source` writes a password to the keychain of whoever runs it, and deletes it
again. On Linux, it can have a keychain of its own, with GNOME Keyring:

```bash
export XDG_DATA_HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d)
env -u DISPLAY -u WAYLAND_DISPLAY dbus-run-session -- bash -c '
    echo -n test | gnome-keyring-daemon --unlock --components=secrets && sleep 1 &&
    cargo test --locked -- --ignored system_keychain'
```
