//! The connections to the nodes, all on one thread.
//!
//! Each node sends its events over one connection that stays open. They only say that something has changed, so the
//! node is asked how it is now. That happens after the stream has begun, so nothing in between is missed.

use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bulkhead_admin_client::{Client, ClientError, Event, Follow};
use cluster_data::{Link, Node, Time};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, channel, unbounded_channel};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::contacts::{Contact, Contacts};
use crate::facts;

/// How long a node may take to answer. Then it counts as lost.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long it may take for a command, which can wait for other nodes.
const COMMAND_PATIENCE: Duration = Duration::from_secs(20);
/// The time between questions that no event leads to. There is none when an app has started, or for how far the standby
/// is behind. A node that is suddenly off sends nothing any more, and is noticed by this too.
const PERIOD: Duration = Duration::from_secs(2);
/// The least time between two rounds of questions, however much happens.
const PAUSE: Duration = Duration::from_millis(100);
/// The time to the second attempt after a failure. It doubles with each one, up to the longest.
const FIRST_DELAY: Duration = Duration::from_millis(500);
const LONGEST_DELAY: Duration = Duration::from_secs(8);
/// Events that can wait for a round of questions. A node that sends faster has to wait too.
const EVENTS: usize = 256;

/// What the thread tells the module.
#[derive(Debug)]
pub(crate) enum News {
    /// This is how the node with that index is now.
    Node(usize, Box<Node>),
    /// Something has happened there.
    Event(usize, Event),
    /// The answer to a command, by its number.
    Done(u64, Result<String, String>),
}

/// A command for a node.
#[derive(Debug)]
struct Order {
    number: u64,
    node: usize,
}

/// Follows the nodes until it is dropped.
#[derive(Debug)]
pub(crate) struct Watch {
    news: Receiver<News>,
    orders: UnboundedSender<Order>,
}

type Tell = Arc<dyn Fn(News) + Send + Sync>;

impl Watch {
    /// Calls `wake` on the thread whenever there is something new.
    pub(crate) fn new(contacts: Contacts, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (sender, news) = mpsc::channel();
        let (orders, receiver) = unbounded_channel();
        thread::spawn(move || run(contacts, receiver, &sender, wake));
        Self { news, orders }
    }

    /// The next news, or `None` if there are none now.
    ///
    /// # Errors
    ///
    /// Fails if the thread is over, which it should never be.
    pub(crate) fn next(&self) -> Result<Option<News>, String> {
        match self.news.try_recv() {
            Ok(news) => Ok(Some(news)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err("the connections have ended".to_owned()),
        }
    }

    /// Has the node with this index hand over to its partner. [`News::Done`] follows with the same number.
    pub(crate) fn switch_over(&self, number: u64, node: usize) {
        // Fails only if the thread is over, and `next` tells of that.
        let _ = self.orders.send(Order { number, node });
    }
}

fn run(
    contacts: Contacts,
    orders: UnboundedReceiver<Order>,
    sender: &Sender<News>,
    wake: impl Fn() + Send + Sync + 'static,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    // Without one, the channel closes, and the module says that the connections have ended.
    let Ok(runtime) = runtime else {
        wake();
        return;
    };
    let sender = sender.clone();
    let tell: Tell = Arc::new(move |news| {
        // Fails only if nobody wants the news any more.
        let _ = sender.send(news);
        wake();
    });
    runtime.block_on(follow_all(contacts, orders, tell));
}

/// Goes on until the other end of `orders` is dropped. All tasks end with it.
async fn follow_all(contacts: Contacts, mut orders: UnboundedReceiver<Order>, tell: Tell) {
    let Contacts { key, nodes } = contacts;
    let mut tasks = JoinSet::new();
    for (index, contact) in nodes.iter().enumerate() {
        tasks.spawn(follow(index, contact.clone(), key.clone(), tell.clone()));
    }
    while let Some(Order { number, node }) = orders.recv().await {
        let (contact, key, tell) = (nodes.get(node).cloned(), key.clone(), tell.clone());
        tasks.spawn(async move {
            let answer = match contact {
                Some(contact) => hand_over(&contact, &key).await,
                None => Err("there is no such node".to_owned()),
            };
            tell(News::Done(number, answer));
        });
    }
}

/// Tells the node to hand over, once. Whoever wants to try again after a failure has to look first.
async fn hand_over(contact: &Contact, key: &Path) -> Result<String, String> {
    let client = client(contact, key)?;
    let nobody_knows = |reason: String| {
        format!(
            "the connection was lost before the answer ({reason}), so it can have happened or not"
        )
    };
    match timeout(COMMAND_PATIENCE, client.switchover()).await {
        Ok(Ok(done)) => Ok(facts::text(&done.message)),
        Ok(Err(ClientError::Api(refusal))) => Err(facts::text(&refusal.error)),
        // Nothing was sent yet.
        Ok(Err(error @ (ClientError::RemoteConnect { .. } | ClientError::Connect { .. }))) => {
            Err(reason(&error))
        }
        Ok(Err(error)) => Err(nobody_knows(reason(&error))),
        Err(_) => Err(nobody_knows("the node does not answer".to_owned())),
    }
}

fn client(contact: &Contact, key: &Path) -> Result<Client, String> {
    Client::remote(contact.address.clone(), key, contact.key.clone())
        .map_err(|error| format!("the key of the operator can't be used: {error}"))
}

/// What is known of a node before the first connection to it.
pub(crate) fn unknown(contact: &Contact) -> Node {
    Node {
        name: contact.name.clone(),
        id: contact.id,
        address: contact.address.clone(),
        link: Link::Connecting,
        problem: None,
        members: Vec::new(),
        standing: None,
        apps: Vec::new(),
    }
}

/// Keeps a connection to one node, forever.
async fn follow(index: usize, contact: Contact, key: PathBuf, tell: Tell) {
    let mut node = unknown(&contact);
    let mut delay = FIRST_DELAY;
    loop {
        let start = Instant::now();
        let ended = match Session::open(&contact, &key).await {
            Ok(session) => session.run(index, &mut node, &tell).await,
            Err(reason) => Err(reason),
        };
        let Err(reason) = ended;
        let since = match node.link {
            Link::Lost { since, .. } => since,
            _ => now(),
        };
        let link = Link::Lost { reason, since };
        if node.link != link {
            node.link = link;
            tell(News::Node(index, Box::new(node.clone())));
        }
        // One that hangs up at once is not asked again and again.
        if start.elapsed() > LONGEST_DELAY {
            delay = FIRST_DELAY;
        }
        sleep(delay).await;
        delay = LONGEST_DELAY.min(delay * 2);
    }
}

/// What to ask a node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Questions {
    /// Its members and its standing.
    cluster: bool,
    apps: bool,
}

impl Questions {
    const ALL: Self = Self {
        cluster: true,
        apps: true,
    };

    /// About what this event can have changed.
    fn after(event: &Event) -> Self {
        match event.kind.as_str() {
            "member" => Self {
                cluster: true,
                apps: false,
            },
            "instance" | "audit" => Self {
                cluster: false,
                apps: true,
            },
            // Some apps run only on the primary. The rest is new, or some events were missed.
            _ => Self::ALL,
        }
    }

    fn add(&mut self, more: Self) {
        self.cluster |= more.cluster;
        self.apps |= more.apps;
    }
}

/// Why each kind of answer can't be used, if so.
#[derive(Debug, Default)]
struct Problems {
    members: Option<String>,
    standing: Option<String>,
    apps: Option<String>,
}

/// A connection to a node, and what goes with it.
struct Session {
    client: Client,
    events: Follow<Event>,
}

impl Session {
    async fn open(contact: &Contact, key: &Path) -> Result<Self, String> {
        let client = client(contact, key)?;
        let events = in_time(client.events()).await?;
        let events = events.map_err(|error| reason(&error))?;
        Ok(Self { client, events })
    }

    /// Goes on until the connection is lost, and then fails with the reason.
    async fn run(self, index: usize, node: &mut Node, tell: &Tell) -> Result<Infallible, String> {
        let Self { client, mut events } = self;
        let (sender, mut reasons) = channel(EVENTS);
        // On its own, so that events reach the user while the node takes its time to answer a question. Ends with this
        // function.
        let mut reader = JoinSet::new();
        let tell_event = tell.clone();
        reader.spawn(async move {
            loop {
                let next = match events.next().await {
                    Ok(Some(event)) => {
                        let questions = Questions::after(&event);
                        tell_event(News::Event(index, event));
                        Ok(questions)
                    }
                    Ok(None) => Err("the node has shut down".to_owned()),
                    Err(error) => Err(reason(&error)),
                };
                let is_over = next.is_err();
                if sender.send(next).await.is_err() || is_over {
                    return;
                }
            }
        });
        let mut questions = Questions::ALL;
        let mut problems = Problems::default();
        let mut last_asked = Instant::now();
        loop {
            let start = Instant::now();
            if questions == Questions::ALL {
                last_asked = start;
            }
            ask(&client, node, questions, &mut problems, index, tell).await?;
            // Also when the node is busy, so that this does not make it worse.
            sleep_until(start + PAUSE).await;
            questions = Questions::default();
            tokio::select! {
                reason = reasons.recv() => {
                    questions.add(reason.unwrap_or_else(|| Err("the connection has ended".to_owned()))?);
                    // All events that are here already lead to one round of questions.
                    while let Ok(reason) = reasons.try_recv() {
                        questions.add(reason?);
                    }
                }
                () = sleep_until(last_asked + PERIOD) => {}
            }
            // Also if there are always other events.
            if last_asked.elapsed() >= PERIOD {
                questions = Questions::ALL;
            }
        }
    }
}

/// Asks the node, and tells the module if anything is different now. Fails if there is no connection any more.
async fn ask(
    client: &Client,
    node: &mut Node,
    questions: Questions,
    problems: &mut Problems,
    index: usize,
    tell: &Tell,
) -> Result<(), String> {
    let mut now = node.clone();
    let members = async {
        if questions.cluster {
            Some(client.members().await)
        } else {
            None
        }
    };
    let standing = async {
        if questions.cluster {
            Some(client.failover().await)
        } else {
            None
        }
    };
    let apps = async {
        if questions.apps {
            Some(client.list().await)
        } else {
            None
        }
    };
    let (members, standing, apps) =
        in_time(async { tokio::join!(members, standing, apps) }).await?;
    if let Some(members) = members {
        usable(members, &mut problems.members, |members| {
            now.members = facts::members(members);
            Ok(())
        })?;
    }
    match standing {
        // A witness is in no pair.
        Some(Err(ClientError::Api(error))) if error.kind == "not_found" => {
            (now.standing, problems.standing) = (None, None);
        }
        Some(standing) => usable(standing, &mut problems.standing, |info| {
            now.standing = Some(facts::standing(&info)?);
            Ok(())
        })?,
        None => {}
    }
    if let Some(apps) = apps {
        usable(apps, &mut problems.apps, |apps| {
            now.apps = facts::apps(apps);
            Ok(())
        })?;
    }
    if now.id.is_none() {
        now.id = facts::own_id(&now.members, now.standing.as_ref());
    }
    let all = [&problems.members, &problems.standing, &problems.apps];
    now.problem = all.into_iter().flatten().next().cloned();
    now.link = Link::Connected;
    if *node != now {
        *node = now;
        tell(News::Node(index, Box::new(node.clone())));
    }
    Ok(())
}

/// Takes an answer, or notes why it is of no use. Fails only if the connection is lost.
fn usable<T>(
    answer: Result<T, ClientError>,
    problem: &mut Option<String>,
    take: impl FnOnce(T) -> Result<(), String>,
) -> Result<(), String> {
    *problem = match answer {
        Ok(answer) => take(answer).err(),
        Err(ClientError::Api(error)) => Some(facts::text(&error.error)),
        // The node and this module can be of different versions.
        Err(ClientError::Decode(_)) => {
            Some("an answer of the node can't be read. It may have another version".to_owned())
        }
        Err(error) => return Err(reason(&error)),
    };
    Ok(())
}

async fn in_time<T>(answer: impl Future<Output = T>) -> Result<T, String> {
    let answer = timeout(PATIENCE, answer).await;
    answer.map_err(|_| "the node does not answer".to_owned())
}

/// Why there is no connection, for the user, who knows which node it is about.
fn reason(error: &ClientError) -> String {
    match error {
        ClientError::RemoteConnect { source, .. } => {
            facts::text(&format!("it can't be reached: {source}"))
        }
        ClientError::Api(error) => facts::text(&format!("it refuses: {}", error.error)),
        ClientError::Decode(_) => "it has sent something that can't be read".to_owned(),
        error => facts::text(&error.to_string()),
    }
}

pub(crate) fn now() -> Time {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let millis = since.map(|since| since.as_millis()).unwrap_or_default();
    Time::try_from(millis).unwrap_or_default()
}
