//! Current values from a node of bulkhead, over HTTP. Its example `scada` has the app `hmi`, which serves them.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use historian_data::Time;
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ureq::http::Response;
use ureq::{Agent, Body, Error};

use crate::live::Live;
use crate::worker::Connection;

/// How long the node may wait for a change before it answers. A chart is behind by this much if nothing changes.
const WAIT: Duration = Duration::from_secs(2);
/// How long an answer may take on top of that.
const PATIENCE: Duration = Duration::from_secs(5);
/// The least time from one answer to the next, however often values change.
const PAUSE: Duration = Duration::from_millis(200);
/// The time to the second attempt after a failure. It doubles with each one, up to the longest.
const FIRST_DELAY: Duration = Duration::from_secs(1);
const LONGEST_DELAY: Duration = Duration::from_secs(8);
const MAX_ANSWER: u64 = 4 * 1024 * 1024;
const MAX_POINTS: usize = 10_000;
/// Letters of an answer that the user gets to see.
const MAX_REASON: usize = 200;

/// Where the node is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) enabled: bool,
    /// The name of the computer and the port, with or without `http://`.
    pub(crate) address: String,
}

impl Settings {
    fn url(&self) -> Result<String, String> {
        let address = self.address.trim();
        if address.starts_with("https:") {
            return Err("encrypted connections are not possible yet".to_owned());
        }
        let host = self.host_and_port();
        if host.is_empty() {
            return Err("the address of the node is missing".to_owned());
        }
        let is_possible = |letter: char| letter.is_alphanumeric() || "-._:[]".contains(letter);
        if !host.chars().all(is_possible) {
            return Err(
                "the address has to be a computer and a port, such as localhost:8080".to_owned(),
            );
        }
        Ok(format!("http://{host}"))
    }

    fn host_and_port(&self) -> &str {
        let address = self.address.trim();
        let address = address.strip_prefix("http://").unwrap_or(address);
        address.trim_end_matches('/')
    }

    /// Whether nobody else can read what is sent.
    pub(crate) fn is_local(&self) -> bool {
        let address = self.host_and_port();
        let has_port = |rest: &str| rest.is_empty() || rest.starts_with(':');
        let mut local = ["localhost", "127.0.0.1", "[::1]"].into_iter();
        address.is_empty() || local.any(|host| address.strip_prefix(host).is_some_and(has_port))
    }
}

/// What the thread tells the module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum News {
    Connection(Connection),
    /// There are more tags than before.
    Tags,
}

/// Follows the values of a node, on a thread of its own. That ends some time after this is dropped, and adds nothing to
/// `live` from then on.
#[derive(Debug)]
pub(crate) struct Follower {
    news: Receiver<News>,
    _stop: Sender<()>,
}

impl Follower {
    /// Calls `wake` on the thread whenever there is something new.
    pub(crate) fn new(
        settings: &Settings,
        live: Arc<Mutex<Live>>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (sender, news) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        let node = Node::new(settings);
        thread::spawn(move || {
            let tell = |news| {
                // Fails only if nobody wants the news any more.
                let _ = sender.send(news);
                wake();
            };
            match node {
                Ok(node) => follow(&node, &live, &stopped, tell),
                Err(reason) => tell(News::Connection(Connection::Missing {
                    reason,
                    tries_again: false,
                })),
            }
        });
        Self { news, _stop: stop }
    }

    /// The next news, if there are any.
    pub(crate) fn next(&self) -> Option<News> {
        self.news.try_recv().ok()
    }
}

/// Goes on until the other end of `stopped` is dropped.
fn follow(node: &Node, live: &Mutex<Live>, stopped: &Receiver<()>, tell: impl Fn(News)) {
    let mut revision = None;
    let mut delay = FIRST_DELAY;
    let mut last = None;
    loop {
        let start = Instant::now();
        let table = node.table(revision);
        let has_new_tags = {
            let mut live = live.lock();
            // Whoever has dropped it clears `live` afterwards.
            if stopped.try_recv() == Err(TryRecvError::Disconnected) {
                return;
            }
            match &table {
                Ok(table) => live.add(now(), &table.values()),
                Err(_) => {
                    live.interrupt(now());
                    false
                }
            }
        };
        let pause = match &table {
            Ok(table) => {
                revision = Some(table.revision);
                delay = FIRST_DELAY;
                PAUSE.saturating_sub(start.elapsed())
            }
            Err(_) => {
                revision = None;
                let pause = delay;
                delay = LONGEST_DELAY.min(delay * 2);
                pause
            }
        };
        let connection = match table {
            Ok(_) => Connection::Connected { problem: None },
            Err(reason) => Connection::Missing {
                reason,
                tries_again: true,
            },
        };
        if last.as_ref() != Some(&connection) {
            tell(News::Connection(connection.clone()));
            last = Some(connection);
        }
        if has_new_tags {
            tell(News::Tags);
        }
        if stopped.recv_timeout(pause) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

/// The values of a node, as it sends them.
#[derive(Debug, Deserialize)]
struct Table {
    /// Another number whenever something has changed.
    revision: u64,
    /// By name, such as `pump-1/holding/0`. The first part is the device.
    points: BTreeMap<String, f64>,
    /// What the state of each device is: `online`, or `offline` with a reason.
    #[serde(default)]
    devices: BTreeMap<String, String>,
}

impl Table {
    /// The node still has the last values of devices that it can't reach. They are not current, so they are left out.
    fn values(&self) -> BTreeMap<String, Option<f64>> {
        let is_offline = |name: &str| {
            let device = name.split('/').next().unwrap_or(name);
            let state = self.devices.get(device);
            state.is_some_and(|state| state.starts_with("offline"))
        };
        let points = self.points.iter();
        let values = points.map(|(name, value)| {
            let value = (!is_offline(name)).then_some(*value);
            (name.clone(), value)
        });
        values.collect()
    }
}

/// The node, as far as this module needs it.
#[derive(Debug)]
pub(crate) struct Node {
    agent: Agent,
    url: String,
}

impl Node {
    /// Fails if the address is not possible. Nothing is sent yet.
    pub(crate) fn new(settings: &Settings) -> Result<Self, String> {
        let config = Agent::config_builder()
            .timeout_global(Some(WAIT + PATIENCE))
            .http_status_as_error(false)
            .max_redirects(0)
            // A node is in the same network. Otherwise the environment could name one.
            .proxy(None)
            .build();
        Ok(Self {
            agent: config.into(),
            url: settings.url()?,
        })
    }

    /// All values, as soon as there is another revision than this one, or after a while.
    fn table(&self, revision: Option<u64>) -> Result<Table, String> {
        let path = match revision {
            Some(revision) => {
                let wait = WAIT.as_millis();
                format!("/scada/points?after={revision}&wait_ms={wait}")
            }
            None => "/scada/points".to_owned(),
        };
        let table: Table = self.get(&path)?;
        if table.points.len() > MAX_POINTS {
            return Err(format!("the node has more than {MAX_POINTS} values"));
        }
        Ok(table)
    }

    pub(crate) fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let body = body(self.agent.get(self.address(path)).call())?;
        serde_json::from_slice(&body)
            .map_err(|error| format!("the node has sent something unexpected: {error}"))
    }

    /// Has the node do something.
    pub(crate) fn post(&self, path: &str) -> Result<(), String> {
        body(self.agent.post(self.address(path)).send_empty())?;
        Ok(())
    }

    fn address(&self, path: &str) -> String {
        format!("{}{path}", self.url)
    }
}

/// What the node has sent, if that is not a refusal.
fn body(answer: Result<Response<Body>, Error>) -> Result<Vec<u8>, String> {
    let mut answer = answer.map_err(|error| reason(&error))?;
    let body = answer.body_mut().with_config().limit(MAX_ANSWER);
    let body = body.read_to_vec().map_err(|error| reason(&error))?;
    let status = answer.status();
    if !status.is_success() {
        let body = String::from_utf8_lossy(&body);
        let line = body.lines().next().unwrap_or_default();
        let line: String = line.chars().take(MAX_REASON).collect();
        return Err(format!("the node has answered {}: {line}", status.as_u16()));
    }
    Ok(body)
}

fn reason(error: &Error) -> String {
    match error {
        Error::Timeout(_) => "the node does not answer".to_owned(),
        Error::HostNotFound => "there is no computer with this name".to_owned(),
        Error::Io(error) => format!("the node can't be reached: {error}"),
        error => format!("the node can't be reached: {error}"),
    }
}

pub(crate) fn now() -> Time {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let micros = since.map(|since| since.as_micros()).unwrap_or_default();
    Time::try_from(micros).unwrap_or_default()
}

#[cfg(test)]
#[path = "bulkhead_tests.rs"]
pub(crate) mod bulkhead_tests;
