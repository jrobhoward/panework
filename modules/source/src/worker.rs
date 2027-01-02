//! The thread that finds values. It may take its time, and the shell goes on meanwhile.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use historian_data::{Message, TagList, Values, ValuesRequest};
use panework::Encoded;
use parking_lot::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::bulkhead::now;
use crate::keychain::Keychain;
use crate::live::Live;
use crate::postgres::{self, Access};
use crate::settings::{Origin, Settings};
use crate::simulation::Simulation;
use crate::tag_page::Change;

/// What a module wants to know, with a number for the answer.
pub(crate) type Question = (u64, Subject);

#[derive(Debug)]
pub(crate) enum Subject {
    Tags,
    Values(ValuesRequest),
    /// To change the tag with this name.
    Describe(String, Change),
}

impl Subject {
    /// The answer if this is not possible.
    pub(crate) fn refuse(&self, number: u64, reason: String) -> News {
        match self {
            Self::Tags => News::Tags(number, Err(reason)),
            Self::Values(_) => News::Values(number, Err(reason)),
            Self::Describe(..) => News::Described(number, Err(reason)),
        }
    }
}

/// What comes from the thread. Large answers are encoded there, so that the panels don't have to wait for it.
#[derive(Debug, PartialEq)]
pub(crate) enum News {
    /// The answer to the question with this number, or why there is none.
    Tags(u64, Result<Encoded<TagList>, String>),
    Values(u64, Result<Encoded<Values>, String>),
    Described(u64, Result<(), String>),
    Connection(Connection),
}

/// How the connection to a database is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Connection {
    Connecting,
    Connected {
        /// Why the password is not kept, if it should be.
        problem: Option<String>,
    },
    Missing {
        reason: String,
        /// Otherwise it needs other settings.
        tries_again: bool,
    },
}

impl Display for Connection {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connecting => write!(f, "Connecting…"),
            Self::Connected { problem: None } => write!(f, "Connected."),
            Self::Connected {
                problem: Some(problem),
            } => write!(
                f,
                "Connected. The password is needed again after a restart, since it could not be kept: {problem}."
            ),
            Self::Missing {
                reason,
                tries_again,
            } => {
                let mut letters = reason.chars();
                let first = letters.next().into_iter().flat_map(char::to_uppercase);
                let first: String = first.collect();
                write!(f, "{first}{}.", letters.as_str())?;
                if *tries_again {
                    write!(f, " Trying again.")?;
                }
                Ok(())
            }
        }
    }
}

/// The other end is a thread. It ends when this is dropped, as soon as it has nothing else to do.
#[derive(Debug)]
pub(crate) struct Worker {
    questions: UnboundedSender<Question>,
    news: Receiver<News>,
}

/// The thread has ended, which it only does after a panic.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ended;

impl Worker {
    /// `password` is one that the user has just entered. Otherwise the keychain is asked if one is needed. The answers
    /// go on with what is in `live`. Calls `wake` on the thread whenever there is something new.
    pub(crate) fn new(
        settings: &Settings,
        password: Option<String>,
        keychain: Arc<dyn Keychain>,
        live: Arc<Mutex<Live>>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (questions, next_questions) = unbounded_channel();
        let (sender, news) = mpsc::channel();
        let outlet = Outlet {
            news: Some(sender),
            live,
            wake: Box::new(wake),
        };
        let settings = settings.clone();
        thread::spawn(move || match settings.origin {
            Origin::Calculated => calculate(next_questions, &outlet),
            Origin::Postgres => {
                let access = Access::new(settings.postgres, password, keychain);
                postgres::work(access, next_questions, &outlet);
            }
        });
        Self { questions, news }
    }

    pub(crate) fn ask(&self, number: u64, subject: Subject) {
        // Fails if the thread has just panicked. `next` says so.
        let _ = self.questions.send((number, subject));
    }

    /// The next news, if there are any.
    pub(crate) fn next(&self) -> Result<Option<News>, Ended> {
        match self.news.try_recv() {
            Ok(news) => Ok(Some(news)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Ended),
        }
    }
}

/// Where the thread puts its news.
pub(crate) struct Outlet {
    /// `None` only at the very end.
    news: Option<Sender<News>>,
    /// What has come in since the program started.
    live: Arc<Mutex<Live>>,
    wake: Box<dyn Fn() + Send>,
}

impl Outlet {
    pub(crate) fn send_tags(&self, number: u64, mut tags: TagList) {
        self.live.lock().add_tags(&mut tags);
        self.send(News::Tags(number, encoded(&tags)));
    }

    /// `values` are the stored ones.
    pub(crate) fn send_values(&self, number: u64, request: &ValuesRequest, mut values: Values) {
        self.live.lock().add_values(request, &mut values);
        self.send(News::Values(number, encoded(&values)));
    }

    pub(crate) fn send(&self, news: News) {
        // Nobody wants the news if there are other settings now. The thread ends when it looks for the next question.
        let _ = self.news.as_ref().map(|sender| sender.send(news));
        (self.wake)();
    }
}

impl Drop for Outlet {
    /// Wakes the module when the thread ends, also after a panic.
    fn drop(&mut self) {
        self.news = None;
        (self.wake)();
    }
}

fn encoded<A: Message>(answer: &A) -> Result<Encoded<A>, String> {
    Encoded::new(answer).map_err(|error| error.to_string())
}

/// Answers with made-up values, until there can't be more questions.
fn calculate(mut questions: UnboundedReceiver<Question>, outlet: &Outlet) {
    let simulation = Simulation::new();
    while let Some((number, subject)) = questions.blocking_recv() {
        match subject {
            Subject::Tags => {
                let tags = simulation.tags();
                outlet.send_tags(number, TagList { tags });
            }
            Subject::Values(request) => {
                let points = usize::try_from(request.points).unwrap_or(1).max(1);
                let range = (request.from, request.to);
                let tags = request.tags.iter();
                let series = tags.map(|tag| simulation.series(tag, range, points, now()));
                let series = series.collect();
                outlet.send_values(number, &request, Values { series });
            }
            // The page does not offer that.
            Subject::Describe(..) => {
                let problem = "the plant is made up".to_owned();
                outlet.send(News::Described(number, Err(problem)));
            }
        }
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod worker_tests;
