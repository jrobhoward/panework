//! Values from a Postgres database.

use std::future::pending;
use std::pin::pin;
use std::time::Duration;

use historian_data::Message as _;
use historian_postgres::{ReadError, Reader, Settings};
use tokio::runtime::Builder;
use tokio::select;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::sleep;

use crate::worker::{Connection, News, Outlet, Question, Subject};

/// The time to the second attempt to connect. It doubles with each one, up to the longest.
const FIRST_DELAY: Duration = Duration::from_secs(1);
const LONGEST_DELAY: Duration = Duration::from_secs(30);

/// Keeps a connection, and answers questions until there can't be more.
pub(crate) fn work(settings: &Settings, questions: UnboundedReceiver<Question>, outlet: &Outlet) {
    let desk = Desk {
        questions,
        outlet,
        problem: None,
    };
    match Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => {
            runtime.block_on(desk.serve(settings));
        }
        Err(error) => outlet.send(News::Connection(Connection::Missing {
            reason: format!("the system does not allow a connection: {error}"),
            tries_again: false,
        })),
    }
}

struct Desk<'a> {
    questions: UnboundedReceiver<Question>,
    outlet: &'a Outlet,
    /// Why there is no connection. `None` until the first attempt has failed.
    problem: Option<ReadError>,
}

impl Desk<'_> {
    /// Returns `None` when there can't be more questions.
    async fn serve(mut self, settings: &Settings) -> Option<()> {
        let mut delay = FIRST_DELAY;
        self.outlet.send(News::Connection(Connection::Connecting));
        loop {
            let connected = self.meanwhile(Reader::connect(settings, None)).await?;
            let problem = match connected {
                Ok(reader) => {
                    delay = FIRST_DELAY;
                    self.problem = None;
                    self.outlet.send(News::Connection(Connection::Connected));
                    self.answer(reader).await?
                }
                Err(problem) => problem,
            };
            let tries_again = problem.can_pass();
            if self.problem.as_ref() != Some(&problem) {
                self.outlet.send(News::Connection(Connection::Missing {
                    reason: problem.to_string(),
                    tries_again,
                }));
                self.problem = Some(problem);
            }
            if !tries_again {
                return self.meanwhile(pending()).await;
            }
            self.meanwhile(sleep(delay)).await?;
            delay = LONGEST_DELAY.min(delay * 2);
        }
    }

    /// Waits for something. Whoever asks meanwhile hears what the problem is, or waits if there was none yet. Returns
    /// `None` when there can't be more questions.
    async fn meanwhile<T>(&mut self, future: impl Future<Output = T>) -> Option<T> {
        let mut future = pin!(future);
        loop {
            select! {
                result = &mut future => return Some(result),
                question = self.questions.recv(), if self.problem.is_some() => {
                    let (number, _) = question?;
                    let reason = self.problem.as_ref().map(ToString::to_string);
                    self.outlet.send(News::Answer(number, Err(reason.unwrap_or_default())));
                }
            }
        }
    }

    /// Answers questions until the connection is lost, and returns why. `None` when there can't be more questions.
    async fn answer(&mut self, mut reader: Reader) -> Option<ReadError> {
        loop {
            let (number, subject) = select! {
                problem = reader.lost() => return Some(problem),
                question = self.questions.recv() => question?,
            };
            let answer = match subject {
                Subject::Tags => reader.tags().await.map(|tags| tags.encode()),
                Subject::Values(request) => {
                    reader.values(&request).await.map(|values| values.encode())
                }
            };
            let problem = answer.as_ref().err().cloned();
            let answer = answer.map_err(|problem| problem.to_string());
            self.outlet.send(News::Answer(number, answer));
            if let Some(problem) = problem.filter(|problem| !problem.is_connected()) {
                return Some(problem);
            }
        }
    }
}

#[cfg(test)]
#[path = "postgres_tests.rs"]
mod postgres_tests;

#[cfg(unix)]
#[cfg(test)]
#[path = "postgres_server_tests.rs"]
mod postgres_server_tests;
