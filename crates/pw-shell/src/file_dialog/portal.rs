//! On Linux, the desktop shows the dialog. The shell asks it through D-Bus, by way of the XDG desktop portal.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use ashpd::desktop::ResponseError;
use ashpd::desktop::file_chooser::{FileFilter as PortalFilter, SelectedFiles};
use ashpd::{Error, WindowIdentifier, zbus};
use eframe::Frame;
use egui::Context;
use futures_util::future::abortable;
use pw_host::{DialogChoice, DialogContent, FileFilter};
use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle as _};
use tracing::error;
use url::Url;

use super::FileDialog;

/// Opens the dialog, and wakes the shell when the user is done.
pub(crate) fn open(
    title: &str,
    content: &DialogContent,
    ctx: &Context,
    frame: &Frame,
) -> FileDialog {
    let (sender, receiver) = mpsc::channel();
    let (title, content) = (title.to_owned(), content.clone());
    let (ctx, parent) = (ctx.clone(), parent(frame));
    let (choice, abort) = abortable(choose(title, content, parent));
    let thread = thread::spawn(move || {
        let Ok(choice) = pollster::block_on(choice) else {
            // Nobody waits for it any more.
            return;
        };
        // Fails only if the dialog was closed meanwhile.
        let _ = sender.send(choice);
        ctx.request_repaint();
    });
    let close = move || {
        abort.abort();
        // The thread uses the window, which must not go before that.
        if thread.join().is_err() {
            error!("the thread of the system's dialog has panicked");
        }
    };
    FileDialog::new(receiver, Some(Box::new(close)))
}

/// Says to which window the dialog belongs, so that it stays above that. It is shown without this too.
fn parent(frame: &Frame) -> Option<WindowIdentifier> {
    let window = frame.window_handle().ok()?.as_raw();
    let display = frame.display_handle().ok().map(|display| display.as_raw());
    // On Wayland, this waits a moment for the compositor.
    pollster::block_on(WindowIdentifier::from_raw_handle(&window, display.as_ref()))
}

async fn choose(
    title: String,
    content: DialogContent,
    parent: Option<WindowIdentifier>,
) -> DialogChoice {
    match ask(&title, content, parent).await {
        Ok(choice) => choice,
        Err(Error::Response(ResponseError::Cancelled | ResponseError::Other)) => {
            DialogChoice::Nothing
        }
        Err(error) => {
            error!("could not show the system's dialog: {error}");
            DialogChoice::NotShown(format!(
                "the desktop can't show a dialog for files: {error}"
            ))
        }
    }
}

async fn ask(
    title: &str,
    content: DialogContent,
    parent: Option<WindowIdentifier>,
) -> Result<DialogChoice, Error> {
    // The desktop closes the dialog when the connection ends. So each dialog has one of its own.
    let connection = Some(zbus::Connection::session().await?);
    // `modal` is off, so that the rest of the shell can be used meanwhile.
    let request = match content {
        DialogContent::OpenFile { filters } => {
            let open = SelectedFiles::open_file().identifier(parent).title(title);
            let open = open.modal(false).filters(portal_filters(&filters));
            open.connection(connection).send().await?
        }
        DialogContent::SaveFile { file_name, filters } => {
            let save = SelectedFiles::save_file().identifier(parent).title(title);
            let save = save.modal(false).filters(portal_filters(&filters));
            let name = Some(file_name.as_str()).filter(|name| !name.is_empty());
            let save = save.current_name(name).connection(connection);
            save.send().await?
        }
        // The shell shows the others itself.
        _ => {
            return Ok(DialogChoice::NotShown(
                "this is not about a file".to_owned(),
            ));
        }
    };
    let files = request.response()?;
    Ok(files.uris().first().map_or(DialogChoice::Nothing, |uri| {
        let path = to_path(uri.as_str());
        path.map_or_else(
            || DialogChoice::NotShown("the desktop chose something that is not a file".to_owned()),
            DialogChoice::File,
        )
    }))
}

fn to_path(uri: &str) -> Option<PathBuf> {
    Url::parse(uri).ok()?.to_file_path().ok()
}

fn portal_filters(filters: &[FileFilter]) -> Vec<PortalFilter> {
    let filters = filters.iter().map(|filter| {
        let new = PortalFilter::new(&filter.name);
        let patterns = filter.extensions.iter().flat_map(|e| patterns(e));
        patterns.fold(new, |filter, pattern| filter.glob(&pattern))
    });
    filters.collect()
}

/// The desktop tells upper from lower case, unlike other systems.
fn patterns(extension: &str) -> Vec<String> {
    let mut patterns = vec![
        format!("*.{extension}"),
        format!("*.{}", extension.to_lowercase()),
        format!("*.{}", extension.to_uppercase()),
    ];
    patterns.sort_unstable();
    patterns.dedup();
    patterns
}

#[cfg(test)]
#[path = "portal_tests.rs"]
mod portal_tests;
