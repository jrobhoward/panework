use std::path::{Path, PathBuf};

use egui::containers::menu::{MenuBar, SubMenuButton};
use egui::{
    Button, Context, FocusDirection, Id, IntoAtoms, Key, Popup, RichText, SetOpenCommand, Ui, Vec2,
};
use pw_host::Catalogue;

use crate::appearance::Zoom;
use crate::files;
use crate::properties;
use crate::shortcuts::Shortcuts;
use crate::standard::Standard;
use crate::text_command::TextCommand;

/// The menu with what can be done in text.
const EDIT: &str = "Edit";
/// The menu that lists all panels that exist once, along with what modules add to it.
pub(crate) const VIEW: &str = "View";
/// The submenu for new things, which modules fill. It comes first in its menu.
const NEW: [&str; 2] = ["File", "New"];
/// The item for the dialog in which the user chooses a file, and its menu.
pub(crate) const OPEN: [&str; 2] = ["File", "Open…"];
/// The submenu with the files that were opened last, its menu, and the item that forgets them.
pub(crate) const CLEAR_RECENT: [&str; 3] = ["File", "Open recent", "Clear list"];
/// The item that closes the tab that is used, and its menu.
pub(crate) const CLOSE: [&str; 2] = ["File", "Close"];
/// The item that ends the program, and its menu.
pub(crate) const EXIT: [&str; 2] = [
    "File",
    if cfg!(target_os = "macos") {
        "Quit"
    } else {
        "Exit"
    },
];
/// The item for the list of modules in the options, and its menu.
pub(crate) const MODULES: [&str; 2] = ["Tools", "Modules…"];
/// The item for the window with options, and its menu.
pub(crate) const OPTIONS: [&str; 2] = ["Tools", "Options…"];
/// The item that puts the current panel into the strip, and its menu.
pub(crate) const MINIMIZE: [&str; 2] = [VIEW, "Minimize"];
/// The item for the window with saved layouts, and its menus. The layouts themselves are in the same menu.
pub(crate) const MANAGE_LAYOUTS: [&str; 3] = [VIEW, "Layouts", "Manage layouts…"];
/// The item that puts all panels back to where their manifests want them, and its menu.
pub(crate) const RESET_LAYOUT: [&str; 2] = [VIEW, "Reset layout"];
/// The item for the whole screen, and its menu.
pub(crate) const FULL_SCREEN: [&str; 2] = [VIEW, "Full screen"];
/// The item for the texts that explain everything, and its menu.
pub(crate) const DOCUMENTATION: [&str; 2] = ["Help", "Documentation"];
/// The item that lists all shortcuts, and its menu.
pub(crate) const SHORTCUTS: [&str; 2] = ["Help", "Keyboard shortcuts"];
/// The item for the search for commands, and its menu.
pub(crate) const FIND_COMMAND: [&str; 2] = ["Help", "Find command…"];
/// The item that says what the program is, and its menu.
pub(crate) const ABOUT: [&str; 2] = ["Help", "About"];
/// Width of the list of problems, in points.
const PROBLEMS_WIDTH: f32 = 420.0;

/// What the user chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    RunCommand(String),
    /// Shows a panel, or a page of a module.
    ShowPanel(String),
    /// For the panel that the user works in.
    Standard(Standard),
    /// For the text field that the user works in.
    Text(TextCommand),
    /// Lets the user choose a file to open.
    OpenFile,
    /// Opens a file that was opened before.
    OpenRecent(PathBuf),
    /// Forgets which files were opened.
    ClearRecent,
    /// Opens the first menu, for use with the keyboard.
    OpenMenus,
    /// Opens the menu for what is selected in the panel that the user works in.
    OpenSelectionMenu,
    /// Lets the user find a command by its name.
    FindCommand,
    /// Opens the window with options.
    ShowOptions,
    /// Shows the texts that explain everything.
    ShowDocumentation,
    /// Shows the list of modules in the options.
    ShowModules,
    /// Closes the tab that the user works in.
    CloseTab,
    /// Ends the program.
    Exit,
    /// Puts the panel that the user works in into the strip.
    Minimize,
    /// Puts all panels to where they are in a saved layout, by its name.
    UseLayout(String),
    /// Opens the window with the saved layouts.
    ManageLayouts,
    /// Puts all panels back to where their manifests want them.
    ResetLayout,
    /// Makes everything in the window larger or smaller.
    Zoom(Zoom),
    /// Gives the window the whole screen, or ends that.
    FullScreen,
    /// Lists all shortcuts.
    ShowShortcuts,
    /// Says what the program is.
    ShowAbout,
    /// Gives the keyboard to the next panel.
    NextPanel,
    /// Gives the keyboard to the panel before.
    PreviousPanel,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) title: String,
    pub(crate) content: Content,
}

impl Item {
    pub(crate) fn separator() -> Self {
        Self {
            title: String::new(),
            content: Content::Separator,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Content {
    Menu(Vec<Item>),
    Action(Action),
    /// A line between the items around it.
    Separator,
}

/// The menus, built once from the manifests.
#[derive(Debug, Default)]
pub(crate) struct Menus {
    items: Vec<Item>,
    bar: Bar,
}

/// What the menu bar remembers from the last frame.
///
/// egui moves the keyboard focus within a menu and its submenus. The way from one menu of the bar to the next is up to
/// this.
#[derive(Debug, Default)]
struct Bar {
    /// The place of the open menu in the bar, and the ID of its popup.
    open: Option<(usize, Id)>,
    /// The place of the menu to open in the next frame, for the keyboard.
    to_open: Option<usize>,
    /// Where the focus can be: the buttons in the bar, and the items of the open menu.
    stops: Vec<Stop>,
    /// Whether the focus was at one of them.
    has_focus: bool,
}

#[derive(Debug)]
pub(crate) struct Stop {
    pub(crate) id: Id,
    in_submenu: bool,
    opens_submenu: bool,
}

/// What happened in the menus in a frame.
#[derive(Debug, Default)]
pub(crate) struct MenuOutput {
    /// What the user chose.
    pub(crate) chosen: Option<Action>,
    /// Whether the menus were left with the keyboard. The panel from before should get the focus back.
    pub(crate) left: bool,
}

impl Menus {
    pub(crate) fn new(catalogue: &Catalogue) -> Self {
        let mut items = Vec::new();
        if catalogue.file_kinds().next().is_some() {
            insert(&mut items, &OPEN, Action::OpenFile);
            insert(&mut items, &CLEAR_RECENT, Action::ClearRecent);
            separate(&mut items, OPEN[0]);
        }
        for standard in Standard::ALL {
            if standard == Standard::Find {
                separate(&mut items, EDIT);
                for command in TextCommand::ALL {
                    insert(&mut items, &command.path(), Action::Text(command));
                }
                separate(&mut items, EDIT);
            }
            insert(&mut items, &standard.path(), Action::Standard(standard));
        }
        insert(&mut items, &CLOSE, Action::CloseTab);
        insert(&mut items, &DOCUMENTATION, Action::ShowDocumentation);
        insert(&mut items, &SHORTCUTS, Action::ShowShortcuts);
        insert(&mut items, &FIND_COMMAND, Action::FindCommand);
        for menu in ["File", EDIT, "Help"] {
            separate(&mut items, menu);
        }
        for manifest in catalogue.manifests() {
            for menu in &manifest.contributes.menus {
                let path: Vec<&str> = menu.parts().collect();
                insert(&mut items, &path, Action::RunCommand(menu.command.clone()));
            }
        }
        new_first(&mut items);
        for manifest in catalogue.manifests() {
            // The others are opened by their modules, and are not hidden while they are open.
            let panels = manifest.contributes.panels.iter();
            for panel in panels.filter(|panel| !panel.many) {
                let action = Action::ShowPanel(panel.id.clone());
                insert(&mut items, &[VIEW, &panel.title], action);
            }
        }
        if properties::has_panel(catalogue) {
            let action = Action::ShowPanel(properties::PANEL.to_owned());
            insert(&mut items, &[VIEW, properties::TITLE], action);
        }
        separate(&mut items, MODULES[0]);
        insert(&mut items, &MODULES, Action::ShowModules);
        for (path, action) in [
            (MINIMIZE, Action::Minimize),
            (ABOUT, Action::ShowAbout),
            (EXIT, Action::Exit),
        ] {
            let [menu, _] = path;
            separate(&mut items, menu);
            insert(&mut items, &path, action);
        }
        insert(&mut items, &OPTIONS, Action::ShowOptions);
        insert(&mut items, &MANAGE_LAYOUTS, Action::ManageLayouts);
        insert(&mut items, &RESET_LAYOUT, Action::ResetLayout);
        separate(&mut items, VIEW);
        for zoom in Zoom::ALL {
            insert(&mut items, &[VIEW, zoom.title()], Action::Zoom(zoom));
        }
        separate(&mut items, VIEW);
        insert(&mut items, &FULL_SCREEN, Action::FullScreen);
        // The usual order. The others go between, in the order the modules were found.
        items.sort_by_key(|item| match item.title.as_str() {
            "File" => 0,
            EDIT => 1,
            VIEW => 2,
            "Help" => 4,
            _ => 3,
        });
        let bar = Bar::default();
        Self { items, bar }
    }

    /// Lists the saved layouts in their menu.
    pub(crate) fn set_layouts<'a>(&mut self, names: impl Iterator<Item = &'a str>) {
        let [view, layouts, _] = MANAGE_LAYOUTS;
        let Some(menu) = submenu(&mut self.items, view).and_then(|items| submenu(items, layouts))
        else {
            return;
        };
        let item = |name: &str| Item {
            title: name.to_owned(),
            content: Content::Action(Action::UseLayout(name.to_owned())),
        };
        *menu = names.map(item).collect();
        if !menu.is_empty() {
            menu.push(Item::separator());
        }
        insert(&mut self.items, &MANAGE_LAYOUTS, Action::ManageLayouts);
    }

    /// Lists the files that were opened last in their menu, if there is one.
    pub(crate) fn set_recent<'a>(&mut self, paths: impl Iterator<Item = &'a Path>) {
        let [file, recent, _] = CLEAR_RECENT;
        let Some(menu) = submenu(&mut self.items, file).and_then(|items| submenu(items, recent))
        else {
            return;
        };
        let item = |path: &Path| Item {
            title: files::label(path),
            content: Content::Action(Action::OpenRecent(path.to_owned())),
        };
        *menu = paths.map(item).collect();
        if !menu.is_empty() {
            menu.push(Item::separator());
        }
        insert(&mut self.items, &CLEAR_RECENT, Action::ClearRecent);
    }

    pub(crate) fn is_open(&self) -> bool {
        self.bar.open.is_some()
    }

    /// Whether the keyboard focus was in the menus in the last frame.
    pub(crate) fn has_focus(&self) -> bool {
        self.bar.has_focus
    }

    /// Opens the first menu in the next frame, for the keyboard.
    pub(crate) fn open(&mut self) {
        self.bar.to_open = Some(0);
    }

    /// Shows the menu bar and returns what was done in it. Problems have a menu of their own.
    ///
    /// Items for which `can_run` is false are disabled.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        problems: &[String],
        shortcuts: &Shortcuts,
        can_run: &dyn Fn(&Action) -> bool,
    ) -> MenuOutput {
        let Self { items, bar } = self;
        let ctx = ui.ctx().clone();
        let was_used = bar.has_focus && bar.open.is_some();
        let menus = items.len() + usize::from(!problems.is_empty());
        bar.begin(&ctx, menus);
        let mut chosen = None;
        let commands = Commands { shortcuts, can_run };
        let mut stops = Vec::new();
        MenuBar::new().ui(ui, |ui| {
            for (place, item) in items.iter().enumerate() {
                if let Content::Menu(items) = &item.content {
                    bar.menu(ui, place, &item.title, &mut stops, |ui, stops| {
                        show_items(ui, items, false, &commands, stops, &mut chosen);
                    });
                }
            }
            if !problems.is_empty() {
                let title = format!("Problems ({})", problems.len());
                let title = RichText::new(title).color(ui.visuals().warn_fg_color);
                bar.menu(ui, items.len(), title, &mut stops, |ui, _| {
                    ui.set_width(PROBLEMS_WIDTH);
                    for problem in problems {
                        ui.label(problem);
                    }
                });
            }
        });
        if chosen.is_some() {
            // egui does that only after a click with the mouse.
            Popup::close_all(&ctx);
        }
        bar.end(&ctx, stops);
        // Someone who clicks beside the menus wants to go on there.
        let by_mouse = chosen.is_none() && ctx.input(|input| input.pointer.any_click());
        let left = was_used && bar.open.is_none() && !by_mouse;
        MenuOutput { chosen, left }
    }
}

impl Bar {
    /// Finds out whether the user wants to go to the menu beside the open one. `menus` is their number.
    fn begin(&mut self, ctx: &Context, menus: usize) {
        // A shortcut closes them.
        self.open = self.open.filter(|(_, id)| Popup::is_id_open(ctx, *id));
        let Some((place, id)) = self.open else {
            return;
        };
        let [left, right] = ctx.input(|input| {
            [Key::ArrowLeft, Key::ArrowRight]
                .map(|key| input.key_pressed(key) && input.modifiers.is_none())
        });
        let focused = ctx.memory(|memory| memory.focused());
        let stop = self.stops.iter().find(|stop| Some(stop.id) == focused);
        // These are for egui: they open a submenu, or lead back out of one.
        let left = left && !stop.is_some_and(|stop| stop.in_submenu);
        let right = right && !stop.is_some_and(|stop| stop.opens_submenu);
        if left != right {
            let step = if right { 1 } else { menus.saturating_sub(1) };
            self.to_open = (place + step).checked_rem(menus);
            Popup::close_id(ctx, id);
            // Or else egui would move the focus as well.
            ctx.memory_mut(|memory| memory.move_focus(FocusDirection::None));
        }
    }

    /// Adds a menu to the bar.
    fn menu<'a>(
        &mut self,
        ui: &mut Ui,
        place: usize,
        title: impl IntoAtoms<'a>,
        stops: &mut Vec<Stop>,
        contents: impl FnOnce(&mut Ui, &mut Vec<Stop>),
    ) {
        let button = ui.button(title);
        let mut popup = Popup::menu(&button);
        let id = popup.get_id();
        let wanted = self.to_open == Some(place);
        // While a menu is open, the mouse opens the others without a click. One that rests must not: the user may be
        // busy with the keyboard. That is why this is no `MenuButton` of egui.
        let moved = ui.input(|input| input.pointer.delta() != Vec2::ZERO);
        let other_is_open = self.open.is_some_and(|(_, open)| open != id);
        let reached = other_is_open && moved && button.hovered() && !button.clicked();
        if wanted || reached {
            popup = popup.open_memory(Some(SetOpenCommand::Bool(true)));
        }
        if wanted || (reached && self.has_focus) {
            button.request_focus();
        }
        stops.push(Stop {
            id: button.id,
            in_submenu: false,
            opens_submenu: false,
        });
        popup.show(|ui| contents(ui, stops));
        if Popup::is_id_open(ui.ctx(), id) {
            self.open = Some((place, id));
        }
    }

    fn end(&mut self, ctx: &Context, stops: Vec<Stop>) {
        self.to_open = None;
        self.open = self.open.filter(|(_, id)| Popup::is_id_open(ctx, *id));
        let focused = ctx.memory(|memory| memory.focused());
        self.has_focus = stops.iter().any(|stop| Some(stop.id) == focused);
        self.stops = stops;
    }
}

/// What the menus have to know about commands.
pub(crate) struct Commands<'a> {
    pub(crate) shortcuts: &'a Shortcuts,
    pub(crate) can_run: &'a dyn Fn(&Action) -> bool,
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
    if let Some(submenu) = submenu(items, &title) {
        insert(submenu, rest, action);
    } else {
        let mut submenu = Vec::new();
        insert(&mut submenu, rest, action);
        let content = Content::Menu(submenu);
        items.push(Item { title, content });
    }
}

/// The items of the menu with this title.
fn submenu<'a>(items: &'a mut [Item], title: &str) -> Option<&'a mut Vec<Item>> {
    items.iter_mut().find_map(|item| match &mut item.content {
        Content::Menu(items) if item.title == title => Some(items),
        _ => None,
    })
}

/// Adds a line at the end of a menu, if there is such a menu and it does not end with one.
fn separate(items: &mut [Item], menu: &str) {
    for item in items {
        if let Content::Menu(items) = &mut item.content
            && item.title == menu
            && items
                .last()
                .is_some_and(|last| last.content != Content::Separator)
        {
            items.push(Item::separator());
        }
    }
}

/// Moves the submenu for new things to the top of its menu, if modules have any, with a line below.
fn new_first(items: &mut [Item]) {
    let [file, new] = NEW;
    let Some(menu) = submenu(items, file) else {
        return;
    };
    let is_new = |item: &Item| item.title == new && matches!(item.content, Content::Menu(_));
    if let Some(place) = menu.iter().position(is_new) {
        menu[..=place].rotate_right(1);
        menu.insert(1, Item::separator());
    }
}

/// Adds the items of a menu.
pub(crate) fn show_items(
    ui: &mut Ui,
    items: &[Item],
    in_submenu: bool,
    commands: &Commands<'_>,
    stops: &mut Vec<Stop>,
    chosen: &mut Option<Action>,
) {
    for (index, item) in items.iter().enumerate() {
        // Two items can have the same title.
        ui.push_id(index, |ui| match &item.content {
            Content::Action(action) => {
                let mut button = Button::new(&item.title);
                if let Some(keys) = commands.shortcuts.text(ui.ctx(), action) {
                    button = button.shortcut_text(keys);
                }
                let enabled = (commands.can_run)(action);
                let button = ui.add_enabled(enabled, button);
                stops.push(Stop {
                    id: button.id,
                    in_submenu,
                    opens_submenu: false,
                });
                if button.clicked() {
                    *chosen = Some(action.clone());
                }
            }
            Content::Separator => {
                // Nothing may follow.
                if index + 1 < items.len() {
                    ui.separator();
                }
            }
            Content::Menu(items) => {
                // egui's own arrow is not in the font.
                let button = Button::new(&item.title).right_text("›");
                let mut inner = Vec::new();
                let (button, _) = SubMenuButton::from_button(button).ui(ui, |ui| {
                    show_items(ui, items, true, commands, &mut inner, chosen)
                });
                stops.push(Stop {
                    id: button.id,
                    in_submenu,
                    opens_submenu: true,
                });
                stops.append(&mut inner);
            }
        });
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod menu_tests;
