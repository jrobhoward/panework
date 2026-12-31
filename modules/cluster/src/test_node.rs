//! Stands in for the nodes of a cluster, with their encryption and their keys. A test decides what they say.
#![allow(clippy::unwrap_used, reason = "only for tests")]

use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use bulkhead_admin_client::PublicKey;
use bulkhead_keys::{admin_server_tls, generate_key, load_key};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{broadcast, oneshot};
use tokio_rustls::TlsAcceptor;

/// Three nodes, and the files that the user has for them.
pub(crate) struct TestCluster {
    dir: TempDir,
    pub(crate) nodes: Vec<TestNode>,
}

pub(crate) struct TestNode {
    name: &'static str,
    address: SocketAddr,
    files: PathBuf,
    said: Arc<Mutex<Said>>,
    events: broadcast::Sender<String>,
    /// `None` while the node is off.
    running: Option<(oneshot::Sender<()>, JoinHandle<()>)>,
}

/// What a node answers.
pub(crate) struct Said {
    pub(crate) members: Value,
    /// `Null` for a witness.
    pub(crate) failover: Value,
    pub(crate) apps: Value,
    pub(crate) command: Command,
    /// Whether it accepts connections but says nothing.
    pub(crate) is_stuck: bool,
    /// The method and the path of each request.
    pub(crate) requests: Vec<String>,
}

/// What a node does when it is told to hand over.
#[derive(Clone, Copy)]
pub(crate) enum Command {
    Accept,
    Refuse,
    /// It hangs up without an answer.
    HangUp,
}

impl TestCluster {
    /// `alpha` is the primary, `beta` the standby and `gamma` the witness.
    pub(crate) fn new() -> Self {
        let dir = TempDir::new().unwrap();
        write_key(dir.path(), "operator");
        let nodes = ["alpha", "beta", "gamma"].into_iter().zip(1..);
        let nodes = nodes.map(|(name, id)| TestNode::new(name, id, dir.path()));
        let cluster = Self {
            nodes: nodes.collect(),
            dir,
        };
        cluster.write_contacts(|_, key| key.to_string());
        cluster
    }

    /// Writes the file with the contacts, with these public keys.
    pub(crate) fn write_contacts(&self, key: impl Fn(&str, &PublicKey) -> String) {
        let mut text = "key = \"operator.key\"\n".to_owned();
        for node in &self.nodes {
            let (name, address) = (node.name, node.address);
            let key = key(name, &public_key(self.dir.path(), name));
            text += &format!(
                "[[node]]\nname = \"{name}\"\naddress = \"{address}\"\nnode_key = \"{key}\"\n"
            );
        }
        fs::write(self.contacts(), text).unwrap();
    }

    pub(crate) fn contacts(&self) -> PathBuf {
        self.dir.path().join("contacts.toml")
    }

    /// Has the nodes say that this one is not there, or that it is again.
    pub(crate) fn hear(&self, id: usize, is_heard: bool) {
        for (index, node) in self.nodes.iter().enumerate() {
            if index + 1 != id {
                node.say().members[id - 1]["reachable"] = json!(is_heard);
                let event = if is_heard { "reachable" } else { "unreachable" };
                node.tell(&json!({ "kind": "member", "event": event, "node": id }));
            }
        }
    }

    /// Makes one node the primary and the other one something else.
    pub(crate) fn promote(&self, primary: usize, other: &str, epoch: u64) {
        let roles = [(primary, "primary"), (3 - primary, other)];
        for (id, role) in roles {
            let node = &self.nodes[id - 1];
            {
                let mut said = node.say();
                said.failover["role"] = json!(role);
                said.failover["epoch"] = json!(epoch);
            }
            node.tell(&json!({
                "kind": "failover", "event": "leadership", "role": role, "epoch": epoch,
                "may_run": role == "primary", "awaiting_confirmation": false
            }));
        }
    }
}

impl TestNode {
    fn new(name: &'static str, id: u32, files: &Path) -> Self {
        write_key(files, name);
        let member = |member: u32| {
            json!({
                "node": member, "creation": 1, "address": format!("127.0.0.1:{member}"),
                "role": if member == 3 { "witness" } else { "member" }, "reachable": true
            })
        };
        let failover = json!({
            "partner": 3_u32.saturating_sub(id), "arbiter": "witness 3", "epoch": 1, "may_run": id == 1,
            "role": if id == 1 { "primary" } else { "standby" }, "awaiting_confirmation": false,
            "partner_reachable": true, "singletons": [],
            "replication": {
                "buckets": ["points"], "commit": 7, "last": 7, "base": 0, "alone": false,
                "partner_matched": if id == 1 { json!(7) } else { Value::Null }
            }
        });
        let app =
            json!({ "name": "ledger", "version": "1.0.0", "status": "running", "instances": 2 });
        let is_witness = id == 3;
        let said = Said {
            members: json!([member(1), member(2), member(3)]),
            failover: if is_witness { Value::Null } else { failover },
            apps: if is_witness { json!([]) } else { json!([app]) },
            command: Command::Accept,
            is_stuck: false,
            requests: Vec::new(),
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut node = Self {
            name,
            address: listener.local_addr().unwrap(),
            files: files.to_owned(),
            said: Arc::new(Mutex::new(said)),
            events: broadcast::channel(1024).0,
            running: None,
        };
        node.serve(listener);
        node
    }

    /// What the node says from now on. It tells nobody that this has changed.
    pub(crate) fn say(&self) -> MutexGuard<'_, Said> {
        self.said.lock().unwrap()
    }

    /// Sends an event to all who listen.
    pub(crate) fn tell(&self, event: &Value) {
        let mut event = event.clone();
        event["time_ms"] = json!(1_000);
        self.tell_line(&event.to_string());
    }

    pub(crate) fn tell_line(&self, line: &str) {
        // Fails if nobody listens.
        let _ = self.events.send(format!("{line}\n"));
    }

    /// How often it was told to hand over.
    pub(crate) fn commands(&self) -> usize {
        let said = self.say();
        let requests = said.requests.iter();
        requests.filter(|line| line.starts_with("POST ")).count()
    }

    /// Ends all connections, and accepts no more.
    pub(crate) fn stop(&mut self) {
        if let Some((stop, thread)) = self.running.take() {
            drop(stop);
            thread.join().unwrap();
        }
    }

    pub(crate) fn start(&mut self) {
        let listener = TcpListener::bind(self.address).unwrap();
        self.serve(listener);
    }

    fn serve(&mut self, listener: TcpListener) {
        let (key, _) = load_key(&key_path(&self.files, self.name)).unwrap();
        let operator = public_key(&self.files, "operator");
        let tls = admin_server_tls(key, Arc::new(move |key| *key == operator)).unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(tls));
        let (stop, stopped) = oneshot::channel::<()>();
        let (said, events) = (Arc::clone(&self.said), self.events.clone());
        let thread = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                tokio::select! {
                    () = accept(listener, acceptor, said, events) => {}
                    _ = stopped => {}
                }
            });
            // The connections end with the runtime.
        });
        self.running = Some((stop, thread));
    }
}

impl Drop for TestNode {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn accept(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    said: Arc<Mutex<Said>>,
    events: broadcast::Sender<String>,
) {
    listener.set_nonblocking(true).unwrap();
    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
    loop {
        let (stream, _) = listener.accept().await.unwrap();
        let (acceptor, said, events) = (acceptor.clone(), Arc::clone(&said), events.clone());
        tokio::spawn(async move {
            // Fails if one of the keys is wrong, or if the other side hangs up.
            if let Ok(stream) = acceptor.accept(stream).await {
                let _ = answer(stream, &said, &events).await;
            }
        });
    }
}

async fn answer(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    said: &Mutex<Said>,
    events: &broadcast::Sender<String>,
) -> std::io::Result<()> {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(stream.read_u8().await?);
    }
    let request = String::from_utf8(request).unwrap();
    // The signature of the operator. That it is right is a matter of bulkhead.
    assert!(request.to_lowercase().contains("bulkhead-auth: "));
    let line = request.lines().next().unwrap();
    let line = line.trim_end_matches(" HTTP/1.1").to_owned();
    let is_stuck = {
        let mut said = said.lock().unwrap();
        said.requests.push(line.clone());
        said.is_stuck
    };
    if is_stuck {
        std::future::pending::<()>().await;
    }
    if line == "GET /v1/events" {
        let mut events = events.subscribe();
        let head = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n";
        stream.write_all(head.as_bytes()).await?;
        stream.flush().await?;
        while let Ok(event) = events.recv().await {
            let chunk = format!("{:x}\r\n{event}\r\n", event.len());
            stream.write_all(chunk.as_bytes()).await?;
            stream.flush().await?;
        }
        return Ok(());
    }
    let (status, body) = {
        let said = said.lock().unwrap();
        let error = |kind: &str, error: &str| json!({ "kind": kind, "error": error });
        match (line.as_str(), said.command) {
            ("GET /v1/cluster", _) => (200, said.members.clone()),
            ("GET /v1/failover", _) if said.failover.is_null() => {
                (404, error("not_found", "this node has no [failover]"))
            }
            ("GET /v1/failover", _) => (200, said.failover.clone()),
            ("GET /v1/apps", _) => (200, said.apps.clone()),
            ("POST /v1/failover/switchover", Command::Accept) => {
                (200, json!({ "message": "handing over" }))
            }
            ("POST /v1/failover/switchover", Command::Refuse) => {
                (409, error("conflict", "this node is not the primary"))
            }
            ("POST /v1/failover/switchover", Command::HangUp) => return Ok(()),
            _ => (404, error("not_found", &line)),
        }
    };
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}

fn key_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.key"))
}

/// Writes a new private key, which only the user may read.
fn write_key(dir: &Path, name: &str) {
    let (pem, _) = generate_key().unwrap();
    let path = key_path(dir, name);
    fs::write(&path, pem).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    }
}

pub(crate) fn public_key(dir: &Path, name: &str) -> PublicKey {
    load_key(&key_path(dir, name)).unwrap().1
}
