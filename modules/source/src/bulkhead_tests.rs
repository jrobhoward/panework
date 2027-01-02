#![allow(non_snake_case)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};

use historian_data::{Message, Series, Values, ValuesRequest};
use proptest::prelude::*;
use rstest::rstest;

use super::*;

pub(crate) const TAG: &str = "pump-1/holding/1";

/// Stands in for a node of bulkhead with the example `scada`. It answers as `hmi` does.
pub(crate) struct TestNode {
    address: SocketAddr,
    state: Arc<Mutex<State>>,
    is_over: Arc<AtomicBool>,
}

/// What the node knows. A test can change it.
pub(crate) struct State {
    revision: u64,
    points: BTreeMap<String, f64>,
    device: String,
    /// The status and the value of each alarm.
    alarms: BTreeMap<String, (&'static str, String)>,
    /// Instead of all that: the status and the text of each answer.
    pub(crate) refusal: Option<(u16, String)>,
    /// The first line of each request.
    pub(crate) requests: Vec<String>,
}

impl TestNode {
    /// On any free port.
    pub(crate) fn new() -> Self {
        Self::on("127.0.0.1:0".parse().unwrap())
    }

    fn on(address: SocketAddr) -> Self {
        let state = State {
            revision: 1,
            points: BTreeMap::from([(TAG.to_owned(), 100.0)]),
            device: "online".to_owned(),
            alarms: BTreeMap::new(),
            refusal: None,
            requests: Vec::new(),
        };
        let listener = TcpListener::bind(address).unwrap();
        let node = Self {
            address: listener.local_addr().unwrap(),
            state: Arc::new(Mutex::new(state)),
            is_over: Arc::default(),
        };
        let (state, is_over) = (Arc::clone(&node.state), Arc::clone(&node.is_over));
        thread::spawn(move || {
            for stream in listener.incoming() {
                if is_over.load(Ordering::Acquire) {
                    return;
                }
                let (state, is_over) = (Arc::clone(&state), Arc::clone(&is_over));
                // Ends with an error when the other side hangs up.
                thread::spawn(move || serve(&stream.unwrap(), &state, &is_over));
            }
        });
        node
    }

    pub(crate) fn address(&self) -> String {
        self.address.to_string()
    }

    /// Changes something, which has a new revision then.
    pub(crate) fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.lock();
        change(&mut state);
        state.revision += 1;
    }

    pub(crate) fn set(&self, value: f64) {
        self.change(|state| {
            state.points.insert(TAG.to_owned(), value);
        });
    }

    pub(crate) fn raise(&self, alarm: &str, value: &str) {
        self.change(|state| {
            let entry = ("active", value.to_owned());
            state.alarms.insert(alarm.to_owned(), entry);
        });
    }

    /// Hangs up, and refuses connections from then on. Returns where another node can start.
    fn stop(self) -> SocketAddr {
        self.is_over.store(true, Ordering::Release);
        // So that the thread looks.
        drop(TcpStream::connect(self.address));
        thread::sleep(Duration::from_millis(100));
        self.address
    }
}

fn serve(mut stream: &TcpStream, state: &Mutex<State>, is_over: &AtomicBool) -> Option<()> {
    let mut reader = BufReader::new(stream);
    loop {
        let mut first = String::new();
        reader
            .read_line(&mut first)
            .ok()
            .filter(|count| *count > 0)?;
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).ok()?;
            let line = line.trim().to_lowercase();
            if let Some(value) = line.strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            if line.is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        state.lock().requests.push(first.trim().to_owned());
        let after = first
            .split("after=")
            .nth(1)
            .and_then(|rest| rest.split('&').next());
        let after: Option<u64> = after.and_then(|after| after.parse().ok());
        let start = Instant::now();
        while after == Some(state.lock().revision) && start.elapsed() < WAIT {
            if is_over.load(Ordering::Acquire) {
                return None;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let (status, body) = answer(&mut state.lock(), &first);
        let head = format!(
            "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all((head + &body).as_bytes()).ok()?;
    }
}

/// For the alarms as `control` does, and for everything else as `hmi`.
fn answer(state: &mut State, request: &str) -> (u16, String) {
    if let Some(refusal) = &state.refusal {
        return refusal.clone();
    }
    if let Some(name) = request.strip_prefix("POST /scada/alarms/") {
        let name = name.split('/').next().unwrap();
        return match state.alarms.get_mut(name) {
            Some((status @ "active", _)) => {
                *status = "acked";
                (200, "{}".to_owned())
            }
            Some(_) => (409, format!("alarm {name} has nothing to acknowledge")),
            None => (404, format!("no alarm {name}")),
        };
    }
    if request.starts_with("GET /scada/alarms ") {
        let alarms = state.alarms.iter().map(|(name, (status, value))| {
            let changed_ms = 1_700_000_000_123_u64;
            let alarm =
                serde_json::json!({ "status": status, "value": value, "changed_ms": changed_ms });
            (name.clone(), alarm)
        });
        let alarms: serde_json::Map<_, _> = alarms.collect();
        return (
            200,
            serde_json::json!({ "version": "1.0.0", "alarms": alarms }).to_string(),
        );
    }
    let table = serde_json::json!({
        "revision": state.revision,
        "pid": "<1.2.3>",
        "points": state.points,
        "devices": { "pump-1": state.device },
    });
    (200, table.to_string())
}

pub(crate) fn settings(address: &str) -> Settings {
    Settings {
        enabled: true,
        address: address.to_owned(),
    }
}

/// A follower, and what it has found.
struct Fixture {
    follower: Follower,
    live: Arc<Mutex<Live>>,
}

impl Fixture {
    fn new(address: &str) -> Self {
        let live = Arc::default();
        let follower = Follower::new(&settings(address), Arc::clone(&live), || {});
        Self { follower, live }
    }

    /// Waits until the connection is like this.
    fn wait_for(&self, is_right: impl Fn(&Connection) -> bool) {
        until(|| {
            let news = std::iter::from_fn(|| self.follower.next());
            let connections = news.filter_map(|news| match news {
                News::Connection(connection) => Some(connection),
                News::Tags => None,
            });
            connections.last().is_some_and(|last| is_right(&last))
        });
    }

    fn series(&self) -> Series {
        let request = ValuesRequest {
            tags: vec![TAG.to_owned()],
            from: 0,
            to: now() + 1_000_000,
            points: 50_000,
        };
        let mut values = Values { series: vec![None] };
        self.live.lock().add_values(&request, &mut values);
        values.series.remove(0).unwrap_or_default()
    }

    /// The values one after another, each only once in a row. A gap is `None`.
    fn values(&self) -> Vec<Option<f64>> {
        let low = self.series().low.into_iter();
        let mut values: Vec<_> = low
            .map(|low| Some(low).filter(|low| !low.is_nan()))
            .collect();
        values.dedup();
        values
    }
}

fn until(mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "nothing has happened"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn is_connected(connection: &Connection) -> bool {
    matches!(connection, Connection::Connected { problem: None })
}

fn is_missing(connection: &Connection) -> bool {
    matches!(connection, Connection::Missing { .. })
}

#[test]
fn follow____value_changes____comes_in_soon_and_with_few_requests() {
    let node = TestNode::new();
    let fixture = Fixture::new(&node.address());
    fixture.wait_for(is_connected);

    let start = Instant::now();
    node.set(150.0);
    until(|| fixture.values() == [Some(100.0), Some(150.0)]);
    let delay = start.elapsed();
    thread::sleep(Duration::from_millis(500));

    assert!(delay < WAIT / 2, "{delay:?}");
    let requests = node.state.lock().requests.clone();
    assert_eq!(requests[0], "GET /scada/points HTTP/1.1");
    assert_eq!(
        requests[1],
        "GET /scada/points?after=1&wait_ms=2000 HTTP/1.1"
    );
    assert!(requests.len() <= 4, "{requests:?}");
}

#[test]
fn follow____values_change_all_the_time____asks_five_times_in_a_second() {
    let node = TestNode::new();
    let fixture = Fixture::new(&node.address());
    fixture.wait_for(is_connected);

    let start = Instant::now();
    let mut value = 0.0;
    while start.elapsed() < Duration::from_secs(1) {
        value += 1.0;
        node.set(value);
        thread::sleep(Duration::from_millis(10));
    }

    let count = node.state.lock().requests.len();
    assert!((3..=7).contains(&count), "{count}");
}

#[test]
fn follow____node_stops_for_a_while____leaves_a_gap_and_goes_on() {
    let node = TestNode::new();
    let fixture = Fixture::new(&node.address());
    fixture.wait_for(is_connected);

    let address = node.stop();
    fixture.wait_for(is_missing);
    let node = TestNode::on(address);
    node.set(7.0);
    fixture.wait_for(is_connected);

    assert_eq!(fixture.values(), [Some(100.0), None, Some(7.0)]);
}

/// The node goes on sending the last values that it had.
#[test]
fn follow____device_is_offline____leaves_a_gap() {
    let node = TestNode::new();
    let fixture = Fixture::new(&node.address());
    fixture.wait_for(is_connected);

    node.change(|state| state.device = "offline: it does not answer".to_owned());
    until(|| fixture.values().len() == 2);
    node.change(|state| state.device = "online".to_owned());

    until(|| fixture.values() == [Some(100.0), None, Some(100.0)]);
}

#[rstest]
#[case(404, "not here\nmore", "the node has answered 404: not here")]
#[case(200, "nonsense", "the node has sent something unexpected: ")]
#[case(
    200,
    r#"{ "revision": 1, "points": { "a/b": "x" } }"#,
    "the node has sent something unexpected: "
)]
#[case(302, "", "the node has answered 302: ")]
fn follow____answer_makes_no_sense____says_so_and_tries_again(
    #[case] status: u16,
    #[case] body: &str,
    #[case] expected: &str,
) {
    let node = TestNode::new();
    node.change(|state| state.refusal = Some((status, body.to_owned())));
    let fixture = Fixture::new(&node.address());

    fixture.wait_for(|connection| {
        let Connection::Missing {
            reason,
            tries_again: true,
        } = connection
        else {
            return false;
        };
        reason.starts_with(expected)
    });
    node.change(|state| state.refusal = None);

    fixture.wait_for(is_connected);
}

#[test]
fn drop____answer_is_on_its_way____adds_nothing_afterwards() {
    let node = TestNode::new();
    let fixture = Fixture::new(&node.address());
    fixture.wait_for(is_connected);
    // The node keeps the next request until something changes.
    until(|| node.state.lock().requests.len() == 2);

    drop(fixture.follower);
    *fixture.live.lock() = Live::default();
    node.set(1.0);
    thread::sleep(Duration::from_millis(100));

    let mut tags = historian_data::TagList::default();
    fixture.live.lock().add_tags(&mut tags);
    assert!(tags.tags.is_empty());
}

#[rstest]
#[case("localhost:8080", "http://localhost:8080", true)]
#[case(" http://127.0.0.1:8080/ ", "http://127.0.0.1:8080", true)]
#[case("[::1]:80", "http://[::1]:80", true)]
#[case("localhost.example.com", "http://localhost.example.com", false)]
#[case("plant-7:8080", "http://plant-7:8080", false)]
fn url____address____is_understood(
    #[case] address: &str,
    #[case] url: &str,
    #[case] is_local: bool,
) {
    let settings = settings(address);

    assert_eq!(settings.url().unwrap(), url);
    assert_eq!(settings.is_local(), is_local);
}

#[rstest]
#[case("")]
#[case("https://localhost")]
#[case("localhost/path")]
#[case("user@localhost")]
#[case("a b")]
fn follow____address_is_not_possible____needs_the_user(#[case] address: &str) {
    let fixture = Fixture::new(address);

    fixture.wait_for(|connection| {
        matches!(
            connection,
            Connection::Missing {
                tries_again: false,
                ..
            }
        )
    });
}

proptest! {
    /// Whatever a node sends, it can be kept, and an answer for a chart comes out of it.
    #[test]
    fn values____any_answer____make_a_possible_series(
        text in "\\PC{0,40}",
        points in prop::collection::btree_map("[a-z/]{0,6}", prop::num::f64::ANY, 0..10),
        devices in prop::collection::btree_map("[a-z]{0,2}", "(online|offline)[a-z :]{0,5}", 0..5),
    ) {
        prop_assert!(serde_json::from_str::<Table>(&text).is_err());
        let names: Vec<String> = points.keys().cloned().collect();
        let table = Table { revision: u64::MAX, points, devices };
        let mut live = Live::default();

        live.add(5, &table.values());
        live.interrupt(6);

        let request = ValuesRequest { tags: names, from: 0, to: 10, points: 1 };
        let mut values = Values { series: vec![None; request.tags.len()] };
        live.add_values(&request, &mut values);
        prop_assert!(Values::decode(&values.encode().unwrap()).is_ok());
    }
}
