use egui::containers::menu::{MenuBar, SubMenuButton};
use egui::{Button, RichText, Ui};
use modshell_host::Catalogue;

use crate::shortcuts::Shortcuts;
use crate::standard::Standard;

/// The menu that lists all panels that exist once, along with what modules add to it.
const VIEW: &str = "View";
/// Width of the list of problems, in points.
const PROBLEMS_WIDTH: f32 = 420.0;

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    RunCommand(String),
    ShowPanel(String),
    /// For the panel that the user works in.
    Standard(Standard),
}

#[derive(Debug, PartialEq, Eq)]
struct Item {
    title: String,
    content: Content,
}

#[derive(Debug, PartialEq, Eq)]
enum Content {
    Menu(Vec<Item>),
    Action(Action),
    /// A line between the items around it.
    Separator,
}

/// The menus, built once from the manifests.
#[derive(Debug, Default)]
pub(crate) struct Menus {
    items: Vec<Item>,
}

impl Menus {
    pub(crate) fn new(catalogue: &Catalogue) -> Self {
        let mut items = Vec::new();
        for standard in Standard::ALL {
            insert(&mut items, &standard.path(), Action::Standard(standard));
        }
        for item in &mut items {
            if let Content::Menu(items) = &mut item.content {
                items.push(Item {
                    title: String::new(),
                    content: Content::Separator,
                });
            }
        }
        for manifest in catalogue.manifests() {
            for menu in &manifest.contributes.menus {
                let path: Vec<&str> = menu.parts().collect();
                insert(&mut items, &path, Action::RunCommand(menu.command.clone()));
            }
        }
        for manifest in catalogue.manifests() {
            // The others are opened by their modules, and are not hidden while they are open.
            let panels = manifest.contributes.panels.iter();
            for panel in panels.filter(|panel| !panel.many) {
                let action = Action::ShowPanel(panel.id.clone());
                insert(&mut items, &[VIEW, &panel.title], action);
            }
        }
        // The usual order. The others go between, in the order the modules were found.
        items.sort_by_key(|item| match item.title.as_str() {
            "File" => 0,
            "Edit" => 1,
            VIEW => 2,
            "Help" => 4,
            _ => 3,
        });
        Self { items }
    }

    /// Shows the menu bar and returns what was chosen in it. Problems have a menu of their own.
    ///
    /// Items for which `can_run` is false are disabled.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        problems: &[String],
        shortcuts: &Shortcuts,
        can_run: &dyn Fn(&Action) -> bool,
    ) -> Option<Action> {
        let mut chosen = None;
        let commands = Commands { shortcuts, can_run };
        MenuBar::new().ui(ui, |ui| {
            show(ui, &self.items, true, &commands, &mut chosen);
            if !problems.is_empty() {
                let title = format!("Problems ({})", problems.len());
                let title = RichText::new(title).color(ui.visuals().warn_fg_color);
                ui.menu_button(title, |ui| {
                    ui.set_width(PROBLEMS_WIDTH);
                    for problem in problems {
                        ui.label(problem);
                    }
                });
            }
        });
        chosen
    }
}

/// What the menus have to know about commands.
struct Commands<'a> {
    shortcuts: &'a Shortcuts,
    can_run: &'a dyn Fn(&Action) -> bool,
}

/// Adds an item, and the menus on the way to it if they are not there yet.
fn insert(items: &mut Vec<Item>, path: &[&str], action: Action) {
    let Some((title, rest)) = path.split_first() else {
        return;
    };
    let title = (*title).to_owned();
    if rest.is_empty() {
        let content = Content::Action(action);
        items.push(Item { title, content });
        return;
    }
    let submenu = items.iter_mut().find_map(|item| match &mut item.content {
        Content::Menu(submenu) if item.title == title => Some(submenu),
        _ => None,
    });
    if let Some(submenu) = submenu {
        insert(submenu, rest, action);
    } else {
        let mut submenu = Vec::new();
        insert(&mut submenu, rest, action);
        let content = Content::Menu(submenu);
        items.push(Item { title, content });
    }
}

fn show(
    ui: &mut Ui,
    items: &[Item],
    bar: bool,
    commands: &Commands<'_>,
    chosen: &mut Option<Action>,
) {
    for (index, item) in items.iter().enumerate() {
        // Two items can have the same title.
        ui.push_id(index, |ui| match &item.content {
            Content::Action(action) => {
                let mut button = Button::new(&item.title);
                let keys = match action {
                    Action::RunCommand(command_id) => commands.shortcuts.text(ui.ctx(), command_id),
                    Action::Standard(standard) => {
                        let keys = standard.keys().first();
                        keys.map(|keys| ui.ctx().format_shortcut(keys))
                    }
                    Action::ShowPanel(_) => None,
                };
                if let Some(keys) = keys {
                    button = button.shortcut_text(keys);
                }
                let enabled = (commands.can_run)(action);
                if ui.add_enabled(enabled, button).clicked() {
                    *chosen = Some(action.clone());
                }
            }
            Content::Separator => {
                // Nothing may follow.
                if index + 1 < items.len() {
                    ui.separator();
                }
            }
            Content::Menu(items) if bar => {
                ui.menu_button(&item.title, |ui| show(ui, items, false, commands, chosen));
            }
            Content::Menu(items) => {
                // egui's own arrow is not in the font.
                let button = Button::new(&item.title).right_text("›");
                SubMenuButton::from_button(button)
                    .ui(ui, |ui| show(ui, items, false, commands, chosen));
            }
        });
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod menu_tests;
