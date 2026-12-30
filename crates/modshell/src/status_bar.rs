use egui::{Align, Button, Id, Label, Layout, ProgressBar, RichText, Sides, Ui};
use modshell_host::Task;

/// Height of the status bar, in points. It is always there, so that the panels keep their size.
pub(crate) const HEIGHT: f32 = 22.0;
/// Width of a progress bar, in points.
const PROGRESS_WIDTH: f32 = 100.0;
/// Width of the list of all tasks, in points.
const LIST_WIDTH: f32 = 420.0;

/// Shows the status bar at the lower edge of `ui`: the text on the left, and the oldest task on the right. If there
/// are more tasks, a menu lists all of them. Returns the ID of a task that the user cancelled.
pub(crate) fn show(ui: &mut Ui, text: Option<&str>, tasks: &[Task]) -> Option<u64> {
    let mut cancelled = None;
    let bar = egui::Panel::bottom("status bar").resizable(false);
    bar.exact_size(HEIGHT).show(ui, |ui| {
        let tasks = |ui: &mut Ui| {
            // From right to left.
            if tasks.len() > 1 {
                ui.menu_button(format!("{} tasks", tasks.len()), |ui| {
                    ui.set_width(LIST_WIDTH);
                    for task in tasks {
                        ui.push_id(task.id, |ui| list_entry(ui, task, &mut cancelled));
                    }
                });
                ui.separator();
            }
            if let Some(task) = tasks.first() {
                ui.push_id(Id::unique(task.id), |ui| {
                    details(ui, task, &mut cancelled);
                    ui.add(Label::new(title(task)).truncate());
                });
            }
        };
        let text = |ui: &mut Ui| {
            if let Some(text) = text {
                ui.label(text);
            }
        };
        Sides::new().shrink_left().truncate().show(ui, text, tasks);
    });
    cancelled
}

/// The title on the left, and the rest on the right.
fn list_entry(ui: &mut Ui, task: &Task, cancelled: &mut Option<u64>) {
    let title = |ui: &mut Ui| {
        ui.label(title(task)).on_hover_text(&task.module);
    };
    let details = |ui: &mut Ui| details(ui, task, cancelled);
    Sides::new()
        .shrink_left()
        .truncate()
        .show(ui, title, details);
}

fn title(task: &Task) -> &str {
    if task.title.is_empty() {
        &task.module
    } else {
        &task.title
    }
}

/// From right to left: how to cancel the task, and how far it is.
fn details(ui: &mut Ui, task: &Task, cancelled: &mut Option<u64>) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if task.cancelled {
            ui.weak("Cancelling…");
        } else if task.can_cancel && ui.add(Button::new("Cancel").small()).clicked() {
            *cancelled = Some(task.id);
        }
        if let Some(progress) = task.progress {
            let bar = ProgressBar::new(progress).desired_width(PROGRESS_WIDTH);
            ui.add(bar.desired_height(8.0));
        }
        if !task.text.is_empty() {
            ui.label(RichText::new(&task.text).weak());
        }
    });
}
