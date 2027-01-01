#!/usr/bin/env bash
# Three nodes of bulkhead on this computer, for trials of the modules `cluster` and `topology`. See docs/CLUSTER.md.
set -euo pipefail

usage() {
  cat <<'END'
Usage: scripts/cluster.sh <command>

  start           build bulkhead, and start three nodes: alpha, beta and gamma
  start <node>    start one of them again
  kill <node>     end one without a warning, like a crash
  status          say what each node is
  stop            stop all of them, and keep their files
  remove          stop all of them, and delete their files

A node is alpha, beta, gamma, or its number from 1 to 3.

Environment:
  BULKHEAD        the checkout of bulkhead. Default: ../bulkhead beside this repository, or ~/github/public/bulkhead
  CLUSTER_DIR     where the files of the nodes are, with a short path. Default: /tmp/cluster
END
}

NAMES=(none alpha beta gamma)
DIR=${CLUSTER_DIR:-/tmp/cluster}
# Says that this script made the directory, so that it can be deleted.
MARK="$DIR/made-by-panework"

fail() {
  echo "$*" >&2
  exit 1
}

find_bulkhead() {
  local here dir
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  for dir in "${BULKHEAD:-}" "$here/../bulkhead" "$HOME/github/public/bulkhead"; do
    if [ -n "$dir" ] && [ -d "$dir/crates/bulkhead" ]; then
      (cd "$dir" && pwd)
      return
    fi
    # One that was named and is wrong should not lead to another one.
    [ -z "$dir" ] || [ "$dir" != "${BULKHEAD:-}" ] || break
  done
  fail "No checkout of bulkhead was found. BULKHEAD=<directory> before the command names one."
}

number() {
  case $1 in
    1 | alpha) echo 1 ;;
    2 | beta) echo 2 ;;
    3 | gamma) echo 3 ;;
    *) fail "There is no node $1. It is alpha, beta or gamma." ;;
  esac
}

# The process of a node. Fails if it is not running, also if its number belongs to another program by now.
process() {
  local pid
  pid=$(cat "$DIR/$1.pid" 2>/dev/null) || return 1
  ps -p "$pid" -o args= 2>/dev/null | grep -qF "$DIR/node-$1.toml" || return 1
  echo "$pid"
}

ask() {
  local n=$1
  shift
  "$BIN/bulkhead" --socket "$DIR/$n.sock" "$@"
}

role() {
  if [ "$1" = 3 ]; then
    echo witness
  else
    ask "$1" failover 2>/dev/null | sed -n 's/^role: *//p'
  fi
}

# Waits up to 30 seconds until a command succeeds.
wait_for() {
  local try
  for ((try = 0; try < 300; try++)); do
    "$@" >/dev/null 2>&1 && return
    sleep 0.1
  done
  return 1
}

has_pair() {
  case "$(role 1) $(role 2)" in
    "primary standby" | "standby primary") ;;
    *) return 1 ;;
  esac
}

has_app() {
  ask "$1" list | grep -q '^counter '
}

write_files() {
  local n key signer
  # Others could change the files otherwise, if it is in /tmp.
  mkdir -m 700 "$DIR"
  touch "$MARK"
  cd "$DIR"
  "$BIN/bulkhead" keygen signer --no-password >/dev/null
  signer=$(tail -n 1 signer.pub)
  key=$("$BIN/bulkhead" cluster keygen operator.key)
  printf '[operators]\nme = ["%s"]\n' "$key" >operators.toml
  echo '[peers]' >peers.toml
  echo 'key = "operator.key"' >contacts.toml
  for n in 1 2 3; do
    key=$("$BIN/bulkhead" cluster keygen "node-$n.key")
    echo "$n = [\"$key\"]" >>peers.toml
    key=$("$BIN/bulkhead" cluster keygen "admin-$n.key")
    cat >>contacts.toml <<END
[[node]]
name = "${NAMES[$n]}"
id = $n
address = "127.0.0.1:1744$n"
node_key = "$key"
END
    # Short times, so that a failure is noticed after about one second.
    cat >"node-$n.toml" <<END
node = $n
data_dir = "$DIR/data-$n"
admin_socket = "$DIR/$n.sock"
trusted_keys = ["$signer"]
[admin]
address = "127.0.0.1:1744$n"
operators = "$DIR/operators.toml"
key = "$DIR/admin-$n.key"
[cluster]
address = "127.0.0.1:1755$n"
key = "$DIR/node-$n.key"
peers = "$DIR/peers.toml"
heartbeat_interval_ms = 200
node_timeout_ms = 1000
END
  done
  for n in 1 2; do
    cat >>"node-$n.toml" <<END
seeds = ["127.0.0.1:17553"]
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
  cat >>node-3.toml <<END
role = "witness"
[witness]
pair = [1, 2]
first = 1
lease_ms = 2000
margin_ms = 300
END
  # An app that runs only on the primary.
  cp "$SOURCE/examples/counter/bulkhead.toml" counter.toml
  printf '\n[appserver.placement]\nmode = "singleton"\n' >>counter.toml
  "$BIN/bulkhead" bundle counter.toml "$BIN/example-counter" --key signer.key -o counter.rbp >/dev/null
  touch complete
}

start_node() {
  local n=$1
  if process "$n" >/dev/null; then
    echo "${NAMES[$n]} is running already."
    return
  fi
  rm -f "$DIR/$n.sock"
  # It goes on when this script and the terminal end.
  nohup "$BIN/bulkhead" node --config "$DIR/node-$n.toml" >>"$DIR/node-$n.log" 2>&1 </dev/null &
  echo $! >"$DIR/$n.pid"
  if ! wait_for is_up "$n" || ! process "$n" >/dev/null; then
    tail -n 5 "$DIR/node-$n.log" >&2
    fail "${NAMES[$n]} did not start. $DIR/node-$n.log has more."
  fi
  echo "${NAMES[$n]} was started."
}

# Also succeeds if the node has ended, so that nobody waits for it.
is_up() {
  [ -S "$DIR/$1.sock" ] || ! process "$1"
}

is_down() {
  ! process "$1"
}

start_all() {
  local n
  if [ -e "$DIR" ] && [ ! -e "$MARK" ]; then
    fail "$DIR is there already, and is not from this script. CLUSTER_DIR=<directory> before the command names another."
  fi
  if [ -e "$MARK" ] && [ ! -e "$DIR/complete" ]; then
    fail "The files in $DIR are not complete. \"scripts/cluster.sh remove\" deletes them."
  fi
  (cd "$SOURCE" && cargo build --release -p bulkhead -p bulkhead-admin -p bulkhead-runner -p bulkhead-resolve \
    -p example-counter)
  [ -e "$DIR/complete" ] || (write_files)
  for n in 3 1 2; do start_node "$n"; done
  wait_for has_pair || fail "The nodes have not become a primary and a standby. $DIR/node-1.log can say why."
  for n in 1 2; do
    has_app "$n" || ask "$n" deploy "$DIR/counter.rbp" >/dev/null
  done
  echo
  status
  cat <<END

In panework, "Tools/Options…" has the page "Cluster". The file with the contacts is
  $DIR/contacts.toml
END
}

status() {
  local n
  for n in 1 2 3; do
    if process "$n" >/dev/null; then
      echo "${NAMES[$n]}: $(role "$n")"
    else
      echo "${NAMES[$n]}: not running"
    fi
  done
}

kill_node() {
  local pid
  pid=$(process "$1") || fail "${NAMES[$1]} is not running."
  kill -9 "$pid"
  echo "${NAMES[$1]} was killed."
}

stop_all() {
  local n pid
  for n in 1 2 3; do
    if pid=$(process "$n"); then
      kill "$pid"
      wait_for is_down "$n" || fail "${NAMES[$n]} does not stop. Its process is $pid."
      echo "${NAMES[$n]} was stopped."
    fi
  done
}

remove() {
  [ -e "$DIR" ] || fail "There is no $DIR."
  [ -e "$MARK" ] || fail "$DIR is not from this script, so it is not deleted."
  stop_all
  rm -rf "$DIR"
  echo "$DIR was deleted."
}

case $DIR in
  /*) ;;
  *) fail "CLUSTER_DIR has to be a path from the root." ;;
esac
command=${1:-}
case "$command:$#" in
  start:1 | start:2 | status:1)
    SOURCE=$(find_bulkhead)
    BIN="$SOURCE/target/release"
    ;;
esac
case "$command:$#" in
  start:1) start_all ;;
  start:2)
    node=$(number "$2")
    [ -e "$DIR/complete" ] || fail "There are no nodes yet. \"scripts/cluster.sh start\" makes them."
    start_node "$node"
    ;;
  kill:2)
    node=$(number "$2")
    kill_node "$node"
    ;;
  status:1) status ;;
  stop:1) stop_all ;;
  remove:1) remove ;;
  help:1 | -h:1 | --help:1) usage ;;
  *)
    usage >&2
    exit 2
    ;;
esac
