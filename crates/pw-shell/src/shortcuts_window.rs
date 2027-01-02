use egui::style::ScrollAnimation;
use egui::{Context, Grid, Id, Key, Modal, RichText, ScrollArea, Ui, vec2};
use pw_host::Catalogue;

use crate::appearance::Zoom;
use crate::menu::{Action, CLOSE, DOCUMENTATION, EXIT, FIND_COMMAND, FULL_SCREEN, OPEN, OPTIONS};
use crate::shortcuts::Shortcuts;
use crate::standard::Standard;
use crate::text_command::TextCommand;

/// Width of the window, in points.
const WIDTH: f32 = 420.0;
/// Largest height of the list, in points.
const HEIGHT: f32 = 340.0;
/// How far an arrow key moves the list, in points.
const STEP: f32 = 40.0;

/// Lists all keys that do something in the whole program. While this is shown, nothing else can be used.
#[derive(Debug)]
pub(crate) struct ShortcutsWindow {
    groups: Vec<Group>,
    /// Whether it was shown before.
    shown: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct Group {
    title: String,
    /// What is done, and the keys for it.
    rows: Vec<(String, String)>,
}

impl ShortcutsWindow {
    pub(crate) fn new(ctx: &Context, catalogue: &Catalogue, shortcuts: &Shortcuts) -> Self {
        let mut groups = vec![Group {
            title: "In all panels".to_owned(),
            rows: own_rows(ctx, shortcuts),
        }];
        for manifest in catalogue.manifests() {
            let commands = manifest.contributes.commands.iter();
            let rows = commands.filter_map(|command| {
                let keys = shortcuts.text(ctx, &Action::RunCommand(command.id.clone()))?;
                Some((command.title.clone(), keys))
            });
            let rows: Vec<_> = rows.collect();
            if !rows.is_empty() {
                let title = manifest.id.clone();
                groups.push(Group { title, rows });
            }
        }
        Self {
            groups,
            shown: false,
        }
    }

    /// Call it in every frame. Returns whether the user has closed it.
    pub(crate) fn show(&mut self, ctx: &Context) -> bool {
        let modal = Modal::new(Id::unique("panework shortcuts"));
        let response = modal.show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.label(RichText::new("Keyboard shortcuts").heading());
            ui.add_space(4.0);
            // There is nothing in the list that could have the keyboard.
            let moved = ui.input(|input| {
                let pressed = |key, points| if input.key_pressed(key) { points } else { 0.0 };
                pressed(Key::ArrowUp, STEP)
                    + pressed(Key::ArrowDown, -STEP)
                    + pressed(Key::PageUp, HEIGHT)
                    + pressed(Key::PageDown, -HEIGHT)
            });
            let list = ScrollArea::vertical().max_height(HEIGHT);
            list.show(ui, |ui| {
                ui.set_width(ui.available_width());
                // An animation would lose a key that is pressed again before its end.
                let at_once = ScrollAnimation::none();
                ui.scroll_with_delta_animation(vec2(0.0, moved), at_once);
                for group in &self.groups {
                    show_group(ui, group);
                }
            });
            ui.add_space(8.0);
            let close = ui.button("Close");
            if !self.shown {
                // Also takes the keyboard from the panel below.
                close.request_focus();
            }
            close.clicked()
        });
        self.shown = true;
        // Escape, or a click beside it.
        response.inner || response.should_close()
    }
}

/// What the shell does, or a panel because the shell asks for it.
fn own_rows(ctx: &Context, shortcuts: &Shortcuts) -> Vec<(String, String)> {
    let standard = Standard::ALL.map(|one| (one.path()[1], Action::Standard(one)));
    let text = TextCommand::ALL.map(|one| (one.path()[1], Action::Text(one)));
    let zoom = Zoom::ALL.map(|one| (one.title(), Action::Zoom(one)));
    let others = [
        (OPEN[1], Action::OpenFile),
        (FULL_SCREEN[1], Action::FullScreen),
        (CLOSE[1], Action::CloseTab),
        (EXIT[1], Action::Exit),
        (OPTIONS[1], Action::ShowOptions),
        (DOCUMENTATION[1], Action::ShowDocumentation),
        (FIND_COMMAND[1], Action::FindCommand),
        ("Next panel", Action::NextPanel),
        ("Previous panel", Action::PreviousPanel),
        ("Open the menus", Action::OpenMenus),
        (
            "Open the menu for what is selected",
            Action::OpenSelectionMenu,
        ),
    ];
    let all = standard.into_iter().chain(text).chain(zoom).chain(others);
    let rows = all.filter_map(|(title, action)| {
        let keys = shortcuts.all_texts(ctx, &action);
        (!keys.is_empty()).then(|| (title.trim_end_matches('…').to_owned(), keys.join(", ")))
    });
    rows.collect()
}

fn show_group(ui: &mut Ui, group: &Group) {
    ui.add_space(4.0);
    ui.weak(&group.title);
    Grid::new(&group.title)
        .num_columns(2)
        .min_col_width(WIDTH / 2.0)
        .show(ui, |ui| {
            for (title, keys) in &group.rows {
                ui.label(title);
                ui.label(keys);
                ui.end_row();
            }
        });
}

#[cfg(test)]
#[path = "shortcuts_window_tests.rs"]
mod shortcuts_window_tests;
