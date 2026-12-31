//! The thread that finds values. It may take its time, and the shell goes on meanwhile.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use historian_data::{Message, TagList, Time, Values, ValuesRequest};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::keychain::Keychain;
use crate::postgres::{self, Access};
use crate::settings::{Origin, Settings};
use crate::simulation::Simulation;

/// What a module wants to know, with a number for the answer.
pub(crate) type Question = (u64, Subject);

#[derive(Debug)]
pub(crate) enum Subject {
    Tags,
    Values(ValuesRequest),
}

/// What comes from the thread.
#[derive(Debug, PartialEq)]
pub(crate) enum News {
    /// To the question with this number: the encoded answer, or why there is none.
    Answer(u64, Result<Vec<u8>, String>),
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
    /// `password` is one that the user has just entered. Otherwise the keychain is asked if one is needed. Calls `wake`
    /// on the thread whenever there is something new.
    pub(crate) fn new(
        settings: &Settings,
        password: Option<String>,
        keychain: Arc<dyn Keychain>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (questions, next_questions) = unbounded_channel();
        let (sender, news) = mpsc::channel();
        let outlet = Outlet {
            news: Some(sender),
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
    wake: Box<dyn Fn() + Send>,
}

impl Outlet {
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

/// Answers with made-up values, until there can't be more questions.
fn calculate(mut questions: UnboundedReceiver<Question>, outlet: &Outlet) {
    let simulation = Simulation::new();
    while let Some((number, subject)) = questions.blocking_recv() {
        let answer = match subject {
            Subject::Tags => {
                let tags = simulation.tags();
                TagList { tags }.encode()
            }
            Subject::Values(request) => {
                let points = usize::try_from(request.points).unwrap_or(1).max(1);
                let range = (request.from, request.to);
                let tags = request.tags.iter();
                let series = tags.map(|tag| simulation.series(tag, range, points, now()));
                let series = series.collect();
                Values { series }.encode()
            }
        };
        outlet.send(News::Answer(number, Ok(answer)));
    }
}

fn now() -> Time {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let micros = since.map(|since| since.as_micros()).unwrap_or_default();
    Time::try_from(micros).unwrap_or_default()
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod worker_tests;
