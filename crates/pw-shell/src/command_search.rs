use std::mem;
use std::path::Path;

use egui::{
    Align, Align2, Button, Context, Id, Key, Layout, Modal, Modifiers, RichText, ScrollArea,
    TextEdit, Ui, vec2,
};
use pw_host::Catalogue;

use crate::appearance::Zoom;
use crate::files;
use crate::menu::{
    ABOUT, Action, CLEAR_RECENT, CLOSE, DOCUMENTATION, EXIT, FULL_SCREEN, MANAGE_LAYOUTS, MINIMIZE,
    MODULES, OPEN, OPTIONS, RESET_LAYOUT, SHORTCUTS, VIEW,
};
use crate::options;
use crate::properties;
use crate::shortcuts::Shortcuts;
use crate::standard::Standard;
use crate::text_command::TextCommand;

/// Width of the search, in points.
const WIDTH: f32 = 420.0;
/// Space above it, in points.
const TOP: f32 = 48.0;
/// Height of the list, in points.
const LIST_HEIGHT: f32 = 280.0;

/// Finds a command by its name. While this is shown, nothing else can be used.
#[derive(Debug)]
pub(crate) struct CommandSearch {
    entries: Vec<Entry>,
    query: String,
    /// The place of the selected entry among those that are found.
    selected: usize,
    /// Whether it was shown before.
    shown: bool,
}

#[derive(Debug)]
struct Entry {
    title: String,
    /// The menu that it is in, or else its module.
    place: String,
    action: Action,
    shortcut: Option<String>,
}

/// How a search ends.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Cancelled,
    Chosen(Action),
}

impl CommandSearch {
    /// Offers what `can_run` allows now. `layouts` are the names of those that are saved, and `recent` the files that were
    /// opened last.
    pub(crate) fn new<'a>(
        ctx: &Context,
        catalogue: &Catalogue,
        layouts: impl Iterator<Item = &'a str>,
        recent: impl Iterator<Item = &'a Path>,
        shortcuts: &Shortcuts,
        can_run: &dyn Fn(&Action) -> bool,
    ) -> Self {
        let mut entries = Vec::new();
        let mut add = |title: &str, place: String, action: Action| {
            if can_run(&action) {
                entries.push(Entry {
                    title: title.to_owned(),
                    place,
                    shortcut: shortcuts.text(ctx, &action),
                    action,
                });
            }
        };
        for standard in Standard::ALL {
            let [menu, title] = standard.path();
            add(title, menu.to_owned(), Action::Standard(standard));
        }
        for command in TextCommand::ALL {
            let [menu, title] = command.path();
            add(title, menu.to_owned(), Action::Text(command));
        }
        for manifest in catalogue.manifests() {
            let contributes = &manifest.contributes;
            for command in &contributes.commands {
                let mut menus = contributes.menus.iter();
                let menu = menus.find(|menu| menu.command == command.id);
                let menu = menu.and_then(|menu| menu.path.rsplit_once('/'));
                let place = menu.map_or(manifest.id.as_str(), |(menu, _)| menu);
                let action = Action::RunCommand(command.id.clone());
                add(&command.title, place.to_owned(), action);
            }
        }
        for manifest in catalogue.manifests() {
            let panels = manifest.contributes.panels.iter();
            for panel in panels.filter(|panel| !panel.many) {
                let action = Action::ShowPanel(panel.id.clone());
                add(&panel.title, VIEW.to_owned(), action);
            }
        }
        if properties::has_panel(catalogue) {
            let action = Action::ShowPanel(properties::PANEL.to_owned());
            add(properties::TITLE, VIEW.to_owned(), action);
        }
        let [_, menu, manage] = MANAGE_LAYOUTS;
        for name in layouts {
            let action = Action::UseLayout(name.to_owned());
            add(name, menu.to_owned(), action);
        }
        add(manage, VIEW.to_owned(), Action::ManageLayouts);
        let [_, menu, _] = CLEAR_RECENT;
        for path in recent {
            let action = Action::OpenRecent(path.to_owned());
            add(&files::label(path), menu.to_owned(), action);
        }
        for ([menu, title], action) in [
            (OPEN, Action::OpenFile),
            (CLOSE, Action::CloseTab),
            (MINIMIZE, Action::Minimize),
            (RESET_LAYOUT, Action::ResetLayout),
            (FULL_SCREEN, Action::FullScreen),
            (MODULES, Action::ShowModules),
            (OPTIONS, Action::ShowOptions),
            (DOCUMENTATION, Action::ShowDocumentation),
            (SHORTCUTS, Action::ShowShortcuts),
            (ABOUT, Action::ShowAbout),
            (EXIT, Action::Exit),
        ] {
            add(title, menu.to_owned(), action);
        }
        for zoom in Zoom::ALL {
            add(zoom.title(), VIEW.to_owned(), Action::Zoom(zoom));
        }
        for page in options::pages(catalogue) {
            let action = Action::ShowPanel(page.id.clone());
            add(&page.title, "Options".to_owned(), action);
        }
        Self {
            entries,
            query: String::new(),
            selected: 0,
            shown: false,
        }
    }

    /// Call it in every frame until it returns something.
    pub(crate) fn show(&mut self, ctx: &Context) -> Option<Outcome> {
        let id = Id::unique("panework command search");
        let area = Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, TOP));
        let response = Modal::new(id).area(area).show(ctx, |ui| {
            ui.set_width(WIDTH);
            self.contents(ui)
        });
        // Escape, or a click beside it.
        let cancelled = response.should_close().then_some(Outcome::Cancelled);
        response.inner.map(Outcome::Chosen).or(cancelled)
    }

    fn contents(&mut self, ui: &mut Ui) -> Option<Action> {
        // In the first frame, Enter may still be the one that has opened this from a menu.
        let is_new = !mem::replace(&mut self.shown, true);
        // Taken before the field sees them.
        let [up, down, enter] = [Key::ArrowUp, Key::ArrowDown, Key::Enter].map(|key| {
            let pressed = ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            pressed && !is_new
        });
        let field = TextEdit::singleline(&mut self.query)
            .hint_text("Find a command")
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        if !field.has_focus() {
            // Also after Tab. The arrow keys lead to the entries.
            field.request_focus();
        }
        if field.changed() {
            self.selected = 0;
        }
        let found = find(&self.entries, &self.query);
        let last = found.len().saturating_sub(1);
        if down {
            self.selected = if self.selected < last {
                self.selected + 1
            } else {
                0
            };
        }
        if up {
            self.selected = self.selected.checked_sub(1).unwrap_or(last);
        }
        ui.add_space(4.0);
        if found.is_empty() {
            ui.weak("No command that can be used now has this name.");
            return None;
        }
        let mut chosen = None;
        let list = ScrollArea::vertical().max_height(LIST_HEIGHT);
        list.show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                for (index, entry) in found.iter().enumerate() {
                    let is_selected = index == self.selected;
                    let place = RichText::new(&entry.place).weak();
                    let mut row = Button::selectable(is_selected, (&entry.title, place));
                    if let Some(shortcut) = &entry.shortcut {
                        row = row.shortcut_text(shortcut);
                    }
                    let row = ui.add(row);
                    if is_selected && (up || down) {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() || (is_selected && enter) {
                        chosen = Some(entry.action.clone());
                    }
                }
            });
        });
        chosen
    }
}

/// The entries that have every word of the query, the best ones first.
fn find<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = query.to_lowercase();
    let ranked = entries.iter().filter_map(|entry| {
        let title = entry.title.to_lowercase();
        let place = entry.place.to_lowercase();
        let ranks = query
            .split_whitespace()
            .map(|word| rank(&title, &place, word));
        // `None` if one of the words is missing.
        Some((ranks.sum::<Option<u32>>()?, entry))
    });
    let mut ranked: Vec<(u32, &Entry)> = ranked.collect();
    // Keeps the order of those that are equally good.
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

/// How well a word fits. Less is better, and `None` means not at all. Everything is in lower case.
fn rank(title: &str, place: &str, word: &str) -> Option<u32> {
    let mut parts = title.split(|c: char| !c.is_alphanumeric());
    if title.starts_with(word) {
        Some(0)
    } else if parts.any(|part| part.starts_with(word)) {
        Some(1)
    } else if title.contains(word) {
        Some(2)
    } else if place.contains(word) {
        Some(3)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "command_search_tests.rs"]
mod command_search_tests;
