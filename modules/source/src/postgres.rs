//! Values from a Postgres database.

use std::future::pending;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use historian_postgres::{ReadError, Reader, Settings};
use tokio::runtime::Builder;
use tokio::select;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::spawn_blocking;
use tokio::time::sleep;

use crate::keychain::Keychain;
use crate::worker::{Connection, News, Outlet, Question, Subject};

/// The time to the second attempt to connect. It doubles with each one, up to the longest.
const FIRST_DELAY: Duration = Duration::from_secs(1);
const LONGEST_DELAY: Duration = Duration::from_secs(30);

/// What is needed to connect.
pub(crate) struct Access {
    settings: Settings,
    password: Option<String>,
    /// Whether the password should go into the keychain once it has worked.
    is_new: bool,
    keychain: Arc<dyn Keychain>,
}

impl Access {
    /// `password` is one that the user has just entered.
    pub(crate) fn new(
        settings: Settings,
        password: Option<String>,
        keychain: Arc<dyn Keychain>,
    ) -> Self {
        Self {
            settings,
            is_new: password.is_some(),
            password,
            keychain,
        }
    }

    /// The keychain is asked only if the server wants a password, since the user may have to unlock it.
    async fn connect(&mut self) -> Result<Reader, ReadError> {
        let connected = Reader::connect(&self.settings, self.password.as_deref()).await;
        let refusal = match connected {
            Err(ReadError::Login(refusal)) if self.password.is_none() => refusal,
            other => return other,
        };
        match self
            .with_keychain(|keychain, settings| keychain.read(settings))
            .await
        {
            Ok(Some(password)) => {
                let reader = Reader::connect(&self.settings, Some(&password)).await?;
                self.password = Some(password);
                Ok(reader)
            }
            Ok(None) => Err(ReadError::Login(refusal)),
            Err(problem) => Err(ReadError::Login(format!(
                "{refusal} (the keychain can't be read: {problem})"
            ))),
        }
    }

    /// Keeps a new password, and returns why that is not possible. It goes on if nobody waits for it.
    fn keep_password(&mut self) -> impl Future<Output = Option<String>> + use<> {
        let password = self.password.clone().filter(|_| self.is_new);
        self.is_new = false;
        let kept = password.map(|password| {
            self.with_keychain(move |keychain, settings| keychain.write(settings, &password))
        });
        async { kept?.await.err() }
    }

    /// On another thread, since the keychain blocks the one that it is called on.
    fn with_keychain<T, F>(&self, action: F) -> impl Future<Output = Result<T, String>> + use<T, F>
    where
        T: Send + 'static,
        F: FnOnce(&dyn Keychain, &Settings) -> Result<T, String> + Send + 'static,
    {
        let (keychain, settings) = (Arc::clone(&self.keychain), self.settings.clone());
        let result = spawn_blocking(move || action(&*keychain, &settings));
        async {
            result
                .await
                .unwrap_or_else(|_| Err("it has failed".to_owned()))
        }
    }
}

/// Keeps a connection, and answers questions until there can't be more.
pub(crate) fn work(access: Access, questions: UnboundedReceiver<Question>, outlet: &Outlet) {
    let desk = Desk {
        questions,
        outlet,
        problem: None,
    };
    match Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => {
            runtime.block_on(desk.serve(access));
            // It would wait for the user if the keychain is still locked.
            runtime.shutdown_background();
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
    async fn serve(mut self, mut access: Access) -> Option<()> {
        let mut delay = FIRST_DELAY;
        self.outlet.send(News::Connection(Connection::Connecting));
        loop {
            let connected = self.meanwhile(access.connect()).await?;
            let problem = match connected {
                Ok(reader) => {
                    delay = FIRST_DELAY;
                    self.problem = None;
                    let connected = Connection::Connected { problem: None };
                    self.outlet.send(News::Connection(connected));
                    self.answer(reader, access.keep_password()).await?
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
    ///
    /// `keeping` ends once the password is kept, or with the reason why not. The user may have to unlock the keychain
    /// first, and nobody has to wait for that.
    async fn answer(
        &mut self,
        mut reader: Reader,
        keeping: impl Future<Output = Option<String>>,
    ) -> Option<ReadError> {
        let mut keeping = pin!(keeping);
        let mut is_keeping = true;
        loop {
            let (number, subject) = select! {
                problem = reader.lost() => return Some(problem),
                question = self.questions.recv() => question?,
                problem = &mut keeping, if is_keeping => {
                    is_keeping = false;
                    if problem.is_some() {
                        let connected = Connection::Connected { problem };
                        self.outlet.send(News::Connection(connected));
                    }
                    continue;
                }
            };
            let outlet = self.outlet;
            let answered = match subject {
                Subject::Tags => {
                    let tags = reader.tags().await;
                    tags.map(|tags| outlet.send_tags(number, tags))
                }
                Subject::Values(request) => {
                    let values = reader.values(&request).await;
                    values.map(|values| outlet.send_values(number, &request, values))
                }
                Subject::Describe(name, change) => {
                    let (unit, description) =
                        (change.unit.as_deref(), change.description.as_deref());
                    let found = reader.describe(&name, unit, description).await;
                    found.map(|found| {
                        let problem = "the database does not have this tag".to_owned();
                        let answer = found.then(Vec::new).ok_or(problem);
                        outlet.send(News::Answer(number, answer));
                    })
                }
            };
            if let Err(problem) = answered {
                outlet.send(News::Answer(number, Err(problem.to_string())));
                if !problem.is_connected() {
                    return Some(problem);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "postgres_tests.rs"]
mod postgres_tests;
