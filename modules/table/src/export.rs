//! Saves the values of a view as a CSV file: the user chooses the file, the source sends the values, and a thread
//! writes them.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use historian_data::{MAX_POINTS, Message, SERVICE, VALUES, Values, ValuesRequest, View};
use jiff::tz::TimeZone;
use modshell_sdk::status_line::NoticeLevel;
use modshell_sdk::{CallError, Host, RequestId, ServiceError, dialogs};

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
    Choosing { dialog: RequestId, view: View },
    /// The source has been asked.
    Reading {
        id: RequestId,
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
    pub(crate) fn answered(
        &mut self,
        id: RequestId,
        answer: Result<Vec<u8>, ServiceError>,
        host: &Host,
    ) {
        match std::mem::take(self) {
            Self::Choosing { dialog, view } if dialog == id => match dialogs::chosen_file(answer) {
                Ok(Some(path)) => match read(&view, path, host) {
                    Ok(reading) => *self = reading,
                    Err(error) => failed(host, &error.to_string()),
                },
                Ok(None) => {}
                Err(error) => failed(host, &error.to_string()),
            },
            Self::Reading {
                id: asked,
                request,
                path,
            } if asked == id => match answer {
                Ok(answer) => *self = write(answer, request, path, host.clone()),
                Err(error) => failed(host, &error.to_string()),
            },
            other => *self = other,
        }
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
    let id = host.request_service(SERVICE, VALUES, &request.encode())?;
    Ok(Export::Reading { id, request, path })
}

/// Writes the file on a thread, since it can have a million values.
fn write(answer: Vec<u8>, request: ValuesRequest, path: PathBuf, host: Host) -> Export {
    let (sender, result) = mpsc::channel();
    let target = path.clone();
    thread::spawn(move || {
        // Dropped last, also after a panic, when the channel is closed already.
        let _wake = Wake(host);
        let result = write_file(&answer, &request, &target);
        // Fails only if the module is gone.
        let _ = sender.send(result);
        drop(sender);
    });
    Export::Writing { result, path }
}

struct Wake(Host);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

fn write_file(
    answer: &[u8],
    request: &ValuesRequest,
    path: &Path,
) -> Result<(usize, bool), String> {
    let values = Values::decode(answer).map_err(|error| error.to_string())?;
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
