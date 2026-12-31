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

`scripts/cluster.sh` starts a primary, a standby and a witness on this computer, with one app, `counter`, that runs only
on the primary. It needs a checkout of bulkhead, and builds that first. If it is neither beside this repository nor in
`~/github/public/bulkhead`, `BULKHEAD=<directory>` before the command names it.

```bash
scripts/cluster.sh start          # build bulkhead, and start alpha, beta and gamma
scripts/cluster.sh kill alpha     # end a node without a warning, like a crash
scripts/cluster.sh start alpha    # start it again
scripts/cluster.sh status         # what each node is
scripts/cluster.sh stop           # stop all, and keep their files
scripts/cluster.sh remove         # stop all, and delete their files
```

In the options, the path of the contacts is `/tmp/cluster/contacts.toml`. The files of the nodes are there too, with
their configurations, keys and logs. `CLUSTER_DIR=<directory>` before the command names another directory, whose path
has to be short.

The nodes go on when the terminal is closed. They use the ports 17441 to 17443 for the admin API, and 17551 to 17553
among each other. Their times are short: a failure is noticed after about one second, and the standby takes over about
two seconds later.

The script was tried on Linux, with bash 5.3.
