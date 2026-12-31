# The historian and bulkhead

The module `source` can follow the current values of a node of [bulkhead](https://github.com/jrobhoward/bulkhead), in
addition to stored or calculated ones. It asks over HTTP. The node needs the example `scada` of the bulkhead
repository, in which the app `hmi` serves the values. Commit cecab07 was tried, on Linux, with one node on the same
computer.

## Turning it on

In the options, on the page "Historian", "Go on with current values from a node of bulkhead" asks for an address, such
as `localhost:8080`. That is the `address` of an `[http.<name>]` section in the configuration of the node. The page
says whether there is a connection, and the status line says so if it is missing.

The values are tags with the names that the node uses, such as `pump-1/holding/0`: the device, the table and the
address of the register. They have no unit. A chart shows them as they come in while its button "Now" is on.

## How it works

- `source` asks for `GET /scada/points`, and then for the same with `?after=<revision>&wait_ms=2000`. The node answers
  as soon as something changes, or after two seconds. There are five answers in a second at most.
- The values stay in memory, about 20,000 of each tag. With changes all the time, that is a bit more than an hour.
  They are gone when the program ends.
- An answer for a chart has the stored values first, and then those that came in after the last stored one. So if
  something else writes the values of the node to Postgres under the same names, both are one line. Nothing in this
  repository does that.
- If the node does not answer, or if it says that a device is offline, the lines have a gap. The node goes on sending
  the last values of such a device, but they are not current.

## Limits

- The answers of the node have no times. So a value has the time at which it arrived, from the clock of this computer.
- `hmi` leaves out everything but whole numbers from 0 to 65535, such as tags with decimals.
- If a value goes up and down again within 0.2 seconds, that can be missed.
- The connection is not encrypted, and there is no password. For another computer, the page has a warning.
- A node with more than 10,000 values is refused.
