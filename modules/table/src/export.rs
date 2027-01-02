//! Saves the values of a view as a CSV file: the user chooses the file, the source sends the values, and a thread
//! writes them.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use historian_data::{MAX_POINTS, VALUES, Values, ValuesRequest, View};
use jiff::tz::TimeZone;
use panework::status_line::NoticeLevel;
use panework::{Answer, CallError, Encoded, Host, RequestId, Waker};

use crate::rows::Rows;

/// Said when a file does not have every value.
const REDUCED: &str = " There were too many values for one file, so some rows have the lowest and highest of \
    several.";

/// One file at a time.
#[derive(Debug, Default)]
pub(crate) enum Export {
    #[default]
    Idle,
    /// The user chooses the file.
    Choosing {
        dialog: RequestId<Option<PathBuf>>,
        view: View,
    },
    /// The source has been asked.
    Reading {
        asked: RequestId<Values>,
        request: ValuesRequest,
        path: PathBuf,
    },
    /// The thread sends the number of rows, and whether some values were put together.
    Writing {
        result: Receiver<Result<(usize, bool), String>>,
        path: PathBuf,
    },
}

impl Export {
    pub(crate) fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    /// Lets the user choose a file for the values of a chart.
    pub(crate) fn start(&mut self, view: &View, host: &Host) {
        if !self.is_idle() {
            notify(host, NoticeLevel::Info, "The last file is not saved yet.");
            return;
        }
        let name = format!("{}.csv", file_name(&view.title));
        match host.save_file("Save values as CSV", &name, &[("CSV", &["csv"])]) {
            Ok(dialog) => {
                *self = Self::Choosing {
                    dialog,
                    view: view.clone(),
                }
            }
            Err(error) => failed(host, &error.to_string()),
        }
    }

    /// Goes on with the answer to one of the requests. Does nothing if it is for something else.
    pub(crate) fn answered(&mut self, answer: &Answer, host: &Host) {
        let next = match self {
            Self::Choosing { dialog, view } => match answer.to(*dialog) {
                None => return,
                Some(Ok(None)) => Ok(Self::Idle),
                Some(Ok(Some(path))) => read(view, path, host).map_err(|error| error.to_string()),
                Some(Err(error)) => Err(error.to_string()),
            },
            Self::Reading {
                asked,
                request,
                path,
            } => match answer.encoded_to(*asked) {
                None => return,
                Some(Ok(values)) => Ok(write(values, request.clone(), path.clone(), host.waker())),
                Some(Err(error)) => Err(error.to_string()),
            },
            _ => return,
        };
        *self = next.unwrap_or_else(|reason| {
            failed(host, &reason);
            Self::Idle
        });
    }

    /// Looks whether the thread is done.
    pub(crate) fn woken(&mut self, host: &Host) {
        let Self::Writing { result, path } = self else {
            return;
        };
        let result = match result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("something went wrong".to_owned()),
        };
        match result {
            Ok((rows, is_reduced)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let mut text = format!("{name} has been saved, with {rows} rows.");
                if is_reduced {
                    text.push_str(REDUCED);
                }
                notify(host, NoticeLevel::Info, &text);
            }
            Err(error) => failed(host, &error),
        }
        *self = Self::Idle;
    }
}

fn read(view: &View, path: PathBuf, host: &Host) -> Result<Export, CallError> {
    let request = ValuesRequest {
        tags: view.tags.clone(),
        from: view.from,
        to: view.to,
        points: MAX_POINTS,
    };
    let asked = host.request_service(VALUES, &request)?;
    Ok(Export::Reading {
        asked,
        request,
        path,
    })
}

/// Writes the file on a thread, since it can have a million values.
fn write(answer: Encoded<Values>, request: ValuesRequest, path: PathBuf, waker: Waker) -> Export {
    let (sender, result) = mpsc::channel();
    let target = path.clone();
    thread::spawn(move || {
        // Dropped last, also after a panic, when the channel is closed already.
        let _wake = Wake(waker);
        let result = write_file(&answer, &request, &target);
        // Fails only if the module is gone.
        let _ = sender.send(result);
        drop(sender);
    });
    Export::Writing { result, path }
}

struct Wake(Waker);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.wake();
    }
}

fn write_file(
    answer: &Encoded<Values>,
    request: &ValuesRequest,
    path: &Path,
) -> Result<(usize, bool), String> {
    let values = answer.decode().map_err(|error| error.to_string())?;
    let rows = Rows::new(request, values).ok_or("the source has sent something else")?;
    fs::write(path, rows.csv(&TimeZone::system())).map_err(|error| error.to_string())?;
    Ok((rows.count(), rows.is_reduced()))
}

/// Without characters that file names can't have on some systems.
fn file_name(title: &str) -> String {
    let name = title.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "-");
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() {
        "Values".to_owned()
    } else {
        name.to_owned()
    }
}

fn failed(host: &Host, reason: &str) {
    let text = format!("The values were not saved: {reason}.");
    notify(host, NoticeLevel::Warning, &text);
}

fn notify(host: &Host, level: NoticeLevel, text: &str) {
    // There is no other place to say it.
    let _ = host.notify(level, text);
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;
