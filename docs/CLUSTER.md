# A cluster of bulkhead

The modules `cluster` and `topology` show the state of a cluster of [bulkhead](https://github.com/jrobhoward/bulkhead).
Such a cluster typically has three nodes: a primary, a standby, and a witness that decides between the two. modshell
keeps a connection to each of them.

`BULKHEAD.md` is about something else: the values that an app on one node offers to the historian.

## Turning it on

In the options, on the page "Cluster", "Watch a cluster of bulkhead" asks for a file with contacts. It is the one that
`bulkhead shell` uses. Without a path, that is `~/.config/bulkhead/contacts.toml`. It names the file with the private
key of the operator, and has the address and the public key of each node:

```toml
key = "operator.key"

[[node]]
name = "alpha"
id = 1
address = "10.0.0.1:7443"
node_key = "ed25519:…"
```

The address is that of `[admin]` in the configuration of the node. `bulkhead cluster pubkey <file>` prints a public key.
A relative path of the key begins at the file with the contacts.

"Connect" reads the file again, also after a change to it. The page lists each node, and why there is no connection to
it if so.

**The key can do more than watch.** bulkhead has no operators who may only read. Whoever has the key can also deploy,
stop and remove apps. modshell only reads, except for the one command below. It reads the key from its file, and does
not store or show it.

## The view

`View/Topology` has a box for each node, with what the node says itself. While something fails, nodes can disagree, and
then the view shows that.

- **The boxes:** the role, the epoch, the number of apps, and how far the standby is behind with the replicated data.
  Only the primary knows that. Without a connection, the box says what the node was, and since when.
- **The lines:** a solid line means that nodes hear each other. A dashed one with a cross means that at least one of
  them does not hear the other. A dotted one means that neither of them says anything.
- **Below:** what is not as it should be, which app runs where, and the last 200 events since the connection.

## Notifications

The module `cluster` starts with the shell. So these come up without the view being open:

- A node is gone, or is back. It is gone if there is no connection to it and no other node hears it either. If others
  still hear it, only the status line says that there is no connection.
- Another node is the primary, or two nodes say that they are.
- There is no connection to any node, or there is one again.

## Switching the primary over

"Switch over…" in the view, or `Cluster/Switch the primary over…`, has the primary hand over to the standby, after a
question. The node decides, and the view shows the reason if it refuses.

The node answers before the other one has taken over. Until the new primary says so, the view says that it is under way.
If the connection is lost before the answer, nobody knows whether it happened, and the view says that. A command is
never sent twice.

## How it works

- `cluster` has one stream of events from each node, over TLS 1.3 with the keys from the file. That works through the
  remote admin API of bulkhead, and its crate `bulkhead-admin-client`.
- After an event, it asks the node for its members, its role and its apps, ten times in a second at most. It also asks
  every two seconds, since bulkhead has no event for some changes, such as an app that has started.
- A node that does not answer within five seconds counts as lost. After that, there is a new attempt after half a
  second, and then less and less often, up to every eight seconds.
- Other modules can use all of this through the service `bulkhead.cluster`. `libs/cluster-data` describes it.

## Limits

- The clocks of this computer and of the nodes may differ by 60 seconds at most. Otherwise, the node refuses.
- bulkhead makes no promise that a client works with nodes of another version. If an answer can't be read, the view says
  so for that node.
- "The other side's key is not listed" means that the node has another key than the file says, or that the node does not
  know the key of the operator.
- There can be 32 nodes at most. A node that is not in the file is not shown, even if the others know it.
- Events from before the connection are not shown, nor those that a node sent while there was no connection to it.
- Apps can't be deployed, stopped or upgraded, and there are no logs. `source` still has to be told which node to ask,
  and does not follow the primary.
- `cluster` needs Rust 1.99 to be built, and the repository of bulkhead on GitHub.
- It was tried on Linux, with three nodes on the same computer.

## Three nodes for trials

These steps were tried on Linux, in a checkout of bulkhead. They start a primary, a standby and a witness, with one app
that runs only on the primary. `/tmp/cluster` can be any other directory, but its path has to be short.

The nodes have short times, so that a failure is noticed after about one second, and the standby takes over about two
seconds later.

```bash
cargo build --release -p bulkhead -p bulkhead-admin -p bulkhead-runner -p bulkhead-resolve -p example-counter
export PATH="$PWD/target/release:$PATH" COUNTER="$PWD/examples/counter" APPS="$PWD/target/release"
mkdir /tmp/cluster && cd /tmp/cluster
bulkhead keygen signer --no-password
echo "[operators]" > operators.toml
echo "me = [\"$(bulkhead cluster keygen operator.key)\"]" >> operators.toml
echo "[peers]" > peers.toml
echo 'key = "operator.key"' > contacts.toml
names=(none alpha beta gamma)
for n in 1 2 3; do
  echo "$n = [\"$(bulkhead cluster keygen node-$n.key)\"]" >> peers.toml
  cat >> contacts.toml <<END
[[node]]
name = "${names[$n]}"
id = $n
address = "127.0.0.1:1744$n"
node_key = "$(bulkhead cluster keygen admin-$n.key)"
END
  cat > node-$n.toml <<END
node = $n
data_dir = "$PWD/data-$n"
admin_socket = "$PWD/$n.sock"
trusted_keys = ["$(tail -n 1 signer.pub)"]
[admin]
address = "127.0.0.1:1744$n"
operators = "$PWD/operators.toml"
key = "$PWD/admin-$n.key"
[cluster]
address = "127.0.0.1:1755$n"
seeds = ["127.0.0.1:17553"]
key = "$PWD/node-$n.key"
peers = "$PWD/peers.toml"
heartbeat_interval_ms = 200
node_timeout_ms = 1000
END
done
for n in 1 2; do
  cat >> node-$n.toml <<END
[failover]
partner = $((3 - n))
arbiter = "witness"
witness = 3
replication = true
lease_ms = 2000
margin_ms = 300
[buckets.trial]
durability = "disk"
scope = "cluster"
END
done
sed -i '/^seeds/d' node-3.toml
cat >> node-3.toml <<END
role = "witness"
[witness]
pair = [1, 2]
first = 1
lease_ms = 2000
margin_ms = 300
END
start() { bulkhead node --config node-$1.toml >> node-$1.log 2>&1 & echo $! > $1.pid; }
for n in 3 1 2; do start $n; done
```

After a few seconds, the app can be started on both nodes of the pair. Only the primary runs it.

```bash
cp "$COUNTER/bulkhead.toml" counter.toml
printf '\n[appserver.placement]\nmode = "singleton"\n' >> counter.toml
bulkhead bundle counter.toml "$APPS/example-counter" --key signer.key -o counter.rbp
for n in 1 2; do bulkhead --socket $n.sock deploy counter.rbp; done
```

In the options, the path is `/tmp/cluster/contacts.toml`. In the same terminal, `kill -9 $(cat 1.pid)` makes the first
node fail, and `start 1` brings it back.

`kill $(cat ?.pid)` stops all three nodes.
