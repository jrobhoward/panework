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

## Alarms

The module `alarms` lists the alarms that the app `control` of the example raises, and acknowledges them. `View/Alarms`
opens it. It has no address of its own: `source` asks the node once a second, and offers the alarms as the service
`historian.alarms`. The rules for alarms are in the configuration of `control`.

While the pointer is in the panel, no alarm changes its place, so that a click can't meet another one.

## Limits

- The answers of the node have no times. So a value has the time at which it arrived, from the clock of this computer.
- `hmi` leaves out everything but whole numbers from 0 to 65535, such as tags with decimals.
- If a value goes up and down again within 0.2 seconds, that can be missed.
- The connection is not encrypted, and there is no password. For another computer, the page has a warning.
- A node with more than 10,000 values is refused.
- Until the panel with the alarms was opened once, nothing tells the user of an alarm.
- Everybody who can reach the node can acknowledge alarms. The node does not know who did it.

## A node for trials

These steps were tried on Linux, in a checkout of bulkhead, but without `--release`. They start one node with one made-up device, which has four
registers. The first one counts up. `/tmp/node` can be any other directory, but its path has to be short.

```bash
cargo build --release -p bulkhead -p bulkhead-runner -p bulkhead-resolve -p bulkhead-ingress \
  -p bulkhead-modbus --bins --example fake_device \
  -p example-scada-points -p example-scada-hmi -p example-scada-control
export PATH="$PWD/target/release:$PATH" SCADA="$PWD/examples/scada" APPS="$PWD/target/release"
mkdir /tmp/node && cd /tmp/node && bulkhead keygen signer --no-password
cat > policy.toml <<'END'
[apps.points]
grant = ["bulkhead:logging", "bulkhead:keyvalue"]
buckets = ["points"]
[apps.hmi]
grant = ["bulkhead:http-routes", "bulkhead:keyvalue", "bulkhead:logging"]
buckets = ["points"]
[apps.control]
grant = ["bulkhead:http-routes", "bulkhead:keyvalue", "bulkhead:logging", "bulkhead:config", "bulkhead-modbus:modbus"]
buckets = ["points"]
END
cat > node.toml <<END
data_dir = "/tmp/node/data"
admin_socket = "/tmp/node/a.sock"
max_instances = 32
trusted_keys = ["$(tail -n 1 signer.pub)"]
policy = "/tmp/node/policy.toml"
[http.main]
address = "127.0.0.1:18080"
[buckets.points]
durability = "memory"
[extensions."bulkhead-modbus:modbus".devices.pump-1]
address = "127.0.0.1:15021"
poll_ms = 100
timeout_ms = 500
deliver_to = "points"
holding = [{ start = 0, count = 4 }]
END
# One node alone can't replicate anything.
sed 's/"replicated"/"disk"/' "$SCADA/control/bulkhead.toml" > control.toml
"$APPS/examples/fake_device" 127.0.0.1:15021 &
bulkhead node --config node.toml > node.log 2>&1 &
```

As soon as `/tmp/node/a.sock` is there, the apps can be started. The node remembers them.

```bash
export BULKHEAD_SOCKET=/tmp/node/a.sock
bulkhead bundle "$SCADA/points/bulkhead.toml" "$APPS/example-scada-points" --key signer.key -o points.rbp
bulkhead bundle "$SCADA/hmi/bulkhead.toml" "$APPS/example-scada-hmi" --key signer.key -o hmi.rbp
bulkhead bundle control.toml "$APPS/example-scada-control" --key signer.key -o control.rbp
for app in points hmi control; do bulkhead deploy $app.rbp; done
```

The address for the options is `127.0.0.1:18080`. A value above 150 in the second register raises an alarm:

```bash
curl -d '{"device":"pump-1","table":"holding","address":1,"value":200}' http://127.0.0.1:18080/scada/write
```
