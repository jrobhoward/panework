//! On macOS and Windows, `rfd` shows the system's dialog. It can't close one that is open.

use std::sync::mpsc;
use std::thread;

use eframe::Frame;
use egui::Context;
use modshell_host::{Dialog, DialogChoice, DialogContent, FileFilter};
use rfd::{AsyncFileDialog, FileHandle};

use super::FileDialog;

/// Opens the dialog, and wakes the shell when the user is done. macOS wants this on the main thread.
pub(crate) fn open(dialog: &Dialog, ctx: &Context, frame: &Frame) -> FileDialog {
    let (sender, receiver) = mpsc::channel();
    let system = AsyncFileDialog::new()
        .set_parent(frame)
        .set_title(&dialog.title);
    match &dialog.content {
        DialogContent::OpenFile { filters } => {
            wait(with_filters(system, filters).pick_file(), sender, ctx);
        }
        DialogContent::SaveFile { file_name, filters } => {
            let system = with_filters(system, filters).set_file_name(file_name);
            wait(system.save_file(), sender, ctx);
        }
        // The shell shows the others itself.
        _ => {}
    }
    FileDialog::new(receiver, None)
}

fn with_filters(system: AsyncFileDialog, filters: &[FileFilter]) -> AsyncFileDialog {
    let add = |system: AsyncFileDialog, filter: &FileFilter| {
        system.add_filter(&filter.name, &filter.extensions)
    };
    filters.iter().fold(system, add)
}

/// Waits for the user on a thread of its own.
fn wait(
    file: impl Future<Output = Option<FileHandle>> + Send + 'static,
    sender: mpsc::Sender<DialogChoice>,
    ctx: &Context,
) {
    let ctx = ctx.clone();
    thread::spawn(move || {
        let file = pollster::block_on(file);
        let choice = file.map_or(DialogChoice::Nothing, |file| {
            DialogChoice::File(file.path().to_owned())
        });
        // Fails only if nobody waits for it any more.
        let _ = sender.send(choice);
        ctx.request_repaint();
    });
}
