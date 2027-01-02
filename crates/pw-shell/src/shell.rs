use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;
use std::{fmt, mem};

use eframe::glow::Context as Glow;
use eframe::{App, Frame};
use egui::epaint::MarginF32;
use egui::{
    CentralPanel, Context, Event, Id, Key, Margin, Modifiers, Popup, Pos2, RawInput, Ui, Vec2,
    ViewportCommand, WidgetText, vec2,
};
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, LeafNode, NodeIndex, NodePath, Split, Style, TabViewer};
use pw_host::{
    Catalogue, Choices, DialogChoice, DialogContent, HostError, NoticeLevel, Panel, SLOW_FRAME,
    StateDir,
};
use pw_manifest::Dock;
use tracing::error;

use crate::about::About;
use crate::appearance::{Appearance, Zoom};
use crate::away::Away;
use crate::command_search::{CommandSearch, Outcome};
use crate::context_menu::SelectionMenu;
use crate::dialogs::Asked;
use crate::documentation::Documentation;
use crate::file_dialog::{self, FileDialog};
use crate::files::{self, Files, RecentFiles};
use crate::fonts;
use crate::layout::{Layout, Positions, Restored};
use crate::layouts::Layouts;
use crate::layouts_window::{self, LayoutsWindow};
use crate::main_window::{MainWindow, Monitors, WindowSize};
use crate::menu::{Action, Commands, MINIMIZE, MenuOutput, Menus};
use crate::modules::{ModuleChoices, ModulesPage};
use crate::notices::Notices;
use crate::options::{self, Options};
use crate::pointer;
use crate::program::Program;
use crate::properties::{self, Properties};
use crate::question::{Answer, Closing, Question};
use crate::shortcuts::Shortcuts;
use crate::shortcuts_window::ShortcutsWindow;
use crate::standard::Standard;
use crate::status_bar;
use crate::strip::{Strip, Wanted};
#[cfg(target_os = "linux")]
use crate::system_theme::SystemTheme;
use crate::text_command::TextCommand;

/// Share of the height for what is above a bottom panel.
const ABOVE_BOTTOM: f32 = 0.65;
/// Share of the width for a panel at the side.
const SIDE: f32 = 0.25;

/// The place of a menu that was opened with the keyboard, from the corner of the panel.
const MENU_OFFSET: Vec2 = vec2(24.0, 24.0);

/// Seconds between a change and the next time that everything is saved.
const SAVE_DELAY: f64 = 30.0;
/// Name of the file with the layout.
const LAYOUT_FILE: &str = "layout.json";
const LAYOUTS_FILE: &str = "layouts.json";
/// Which modules are used.
const MODULES_FILE: &str = "modules.json";
/// Name of the file with the shell's own options.
const APPEARANCE_FILE: &str = "appearance.json";
/// Name of the file with the files that were opened last.
const RECENT_FILE: &str = "recent.json";

/// The shell's state.
pub(crate) struct Shell {
    menus: Menus,
    shortcuts: Shortcuts,
    main_window: MainWindow,
    /// The open tabs, by panel ID.
    dock: DockState<String>,
    /// The panels that the user has put away.
    strip: Strip,
    /// The panels that the user had open, but whose modules are not used at the moment.
    away: Vec<Away>,
    /// What the last layout says about the panels of such modules. They are not new when the modules are back.
    known_away: Vec<String>,
    /// The titles that such modules have set for panels, by ID.
    titles_away: BTreeMap<String, String>,
    /// The layouts that the user has saved. A copy of a panel that is in one of them is hidden, and not closed, while
    /// another layout is used.
    layouts: Layouts,
    /// The copies that the user has closed although they are in a saved layout. They are closed for good when no layout has
    /// them any more.
    hidden: BTreeSet<String>,
    /// Where the restored windows belong, until the shell's window has its size.
    positions: Option<Positions>,
    /// The size of the shell's window for which they were put there.
    placed_in: Option<Vec2>,
    panels: Panels,
    /// The open panels that are often slow, by ID.
    slow: BTreeSet<String>,
    /// The time from which a frame of a panel is slow.
    slow_frame: Duration,
    /// Whether files were held over the window in the last frame.
    files_held: bool,
    program: Program,
    /// Where everything is saved, unless nothing should be.
    state: Option<StateDir>,
    /// When to save, in egui's time. `None` if nothing has changed.
    save_at: Option<f64>,
    appearance: Appearance,
    /// Says whether the desktop is light or dark, since winit does not.
    #[cfg(target_os = "linux")]
    system_theme: Option<SystemTheme>,
    options: Options,
    documentation: Documentation,
    /// Space that a floating window has around its content.
    window_frame: MarginF32,
    /// What the user is asked before something closes.
    question: Option<Question>,
    /// The menu for what is selected, while it is shown.
    selection_menu: Option<SelectionMenu>,
    /// The search for commands, while it is shown.
    search: Option<CommandSearch>,
    /// What the program is, while that is shown.
    about: Option<About>,
    /// The list of all shortcuts, while that is shown.
    shortcuts_window: Option<ShortcutsWindow>,
    /// The list of saved layouts, while that is shown.
    layouts_window: Option<LayoutsWindow>,
    /// What to do in a text field, and the ID of its panel. It waits until that has the focus again.
    text_command: Option<(TextCommand, String)>,
    /// What was chosen in the search. It is done in the next frame, when panels can have the focus again.
    found: Option<Action>,
    /// The questions of modules that are shown, by the ID of the dialog.
    asked: HashMap<u64, Asked>,
    /// The system's dialogs that are open, by the ID of the dialog.
    file_dialogs: HashMap<u64, FileDialog>,
    /// The files that the user opens in modules.
    files: Files,
    /// The notifications that are shown.
    notices: Notices,
    /// The panel or settings page that had the keyboard focus last. A menu takes the focus, but is for this one.
    last_focused: Option<String>,
    /// The panel in a tab that had the keyboard focus last.
    last_tab: Option<String>,
    /// The panel to show after a question was answered or cancelled. egui lets no panel have the focus in the frame that
    /// follows a question, so this waits for one frame.
    return_to: Option<String>,
    /// Tabs that can close now. They wait for the start of a frame, since closing one frees its textures, and
    /// the frame before may still have to be painted.
    closing: Vec<String>,
    /// Whether the user has agreed that the shell closes.
    may_close: bool,
    /// Whether a frame was drawn already.
    was_drawn: bool,
}

/// The modules and the panels used so far. A closed panel stays here: its module goes on where it was
/// when the panel opens again, and expects the shell to still have its textures. Only a copy of a panel is
/// gone for good when it closes.
struct Panels {
    catalogue: Catalogue,
    /// Also the pages with properties, which share the tab [`properties::PANEL`].
    created: HashMap<String, Result<Panel, HostError>>,
    properties: Properties,
    /// The tabs that the user wants to close.
    to_close: Vec<String>,
    /// The panel that the user wants to minimize, from the menu of its tab.
    to_minimize: Option<String>,
}

impl fmt::Debug for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tabs = self.dock.iter_all_tabs().map(|(_, id)| id);
        f.debug_struct("Shell")
            .field("tabs", &tabs.collect::<Vec<_>>())
            .field("catalogue", &self.panels.catalogue)
            .finish_non_exhaustive()
    }
}

impl Panels {
    /// The panel or the page with properties, created now if this is its first use. That can load its module.
    fn get(&mut self, panel_id: &str) -> &mut Result<Panel, HostError> {
        let catalogue = &self.catalogue;
        self.created.entry(panel_id.to_owned()).or_insert_with(|| {
            if properties::is_page(catalogue, panel_id) {
                catalogue.create_page(panel_id)
            } else {
                catalogue.create_panel(panel_id)
            }
        })
    }

    /// The ID of what a module draws in this tab. That is the one of the tab, except for the shell's own panel with
    /// properties. `None` if there is nothing in that.
    fn content<'a>(&'a self, panel_id: &'a str) -> Option<&'a str> {
        if panel_id == properties::PANEL {
            self.properties.page(&self.catalogue)
        } else {
            Some(panel_id)
        }
    }

    /// What is in a tab, if that was created and works as far as the shell.
    fn created(&self, panel_id: &str) -> Option<&Panel> {
        self.created.get(self.content(panel_id)?)?.as_ref().ok()
    }

    fn dock(&self, panel_id: &str) -> Dock {
        if panel_id == properties::PANEL {
            return Dock::Right;
        }
        let info = self.catalogue.panel_info(panel_id);
        info.map(|panel| panel.dock).unwrap_or_default()
    }

    /// Whether the panel is known not to work, or has nothing in it. One that was not used yet does not count.
    fn has_failed(&self, panel_id: &str) -> bool {
        let Some(content) = self.content(panel_id) else {
            return true;
        };
        self.created
            .get(content)
            .is_some_and(|panel| panel.as_ref().map_or(true, |panel| panel.error().is_some()))
    }

    /// See [`Panel::frame_time`]. `None` also for a panel that does not work.
    fn frame_time(&self, panel_id: &str) -> Option<Duration> {
        let panel = self.created(panel_id)?;
        panel.frame_time().filter(|_| panel.error().is_none())
    }

    fn title(&self, panel_id: &str) -> String {
        if panel_id == properties::PANEL {
            properties::TITLE.to_owned()
        } else {
            self.catalogue.panel_title(panel_id)
        }
    }

    /// The title of its tab, which says whether something is not saved yet.
    fn title_with_mark(&self, panel_id: &str) -> String {
        let mut title = self.title(panel_id);
        if self.catalogue.is_modified(panel_id) {
            title.push_str(" *");
        }
        title
    }

    /// Whether it is a copy of a panel that can be open several times.
    fn is_copy(&self, panel_id: &str) -> bool {
        let info = self.catalogue.panel_info(panel_id);
        info.is_some_and(|panel| panel.many)
    }

    fn has_focus(&self, panel_id: &str, ctx: &Context) -> bool {
        self.created(panel_id)
            .is_some_and(|panel| panel.has_focus(ctx))
    }

    /// Draws the panel with properties.
    fn show_properties(&mut self, ui: &mut Ui) {
        self.properties.show_choice(ui, &self.catalogue);
        if let Some(page_id) = self.content(properties::PANEL).map(str::to_owned) {
            self.show(ui, &page_id);
        }
    }

    fn show(&mut self, ui: &mut Ui, panel_id: &str) {
        match self.get(panel_id) {
            Ok(panel) => panel.show(ui),
            Err(error) => {
                ui.label(error.to_string());
            }
        }
    }
}

/// Whether there can be a tab for this panel.
fn has_tab(catalogue: &Catalogue, panel_id: &str) -> bool {
    catalogue.panel_info(panel_id).is_some()
        || (panel_id == properties::PANEL && properties::has_panel(catalogue))
}

/// Whether it is a copy of a panel whose module is not used. A copy that is in no layout can't be opened again.
fn is_copy_away(catalogue: &Catalogue, away: &Away) -> bool {
    let info = catalogue.unused_panel_info(&away.panel);
    info.is_some_and(|panel| panel.many)
}

impl Shell {
    /// Prepares `ctx` for drawing. Call it before the first frame, since egui has no fonts until then.
    ///
    /// The layout comes from `state`. The modules' state does not: that is up to the catalogue.
    pub(crate) fn new(
        ctx: &Context,
        catalogue: Catalogue,
        state: Option<StateDir>,
        program: Program,
    ) -> Self {
        ctx.set_fonts(fonts::definitions());
        let saved = state.as_ref();
        let appearance = saved.and_then(|state| read(state, APPEARANCE_FILE, Appearance::decode));
        if let Some(appearance) = appearance {
            appearance.apply(ctx);
        }
        let layout = saved.and_then(|state| read(state, LAYOUT_FILE, Layout::decode));
        let layouts = saved.and_then(|state| read(state, LAYOUTS_FILE, Layouts::decode));
        let layouts = layouts.unwrap_or_default();
        let choices = saved.and_then(|state| read(state, MODULES_FILE, ModuleChoices::decode));
        let choices = choices.unwrap_or_default();
        let recent = saved.and_then(|state| read(state, RECENT_FILE, RecentFiles::decode));
        let recent = recent.unwrap_or_default();
        let shortcuts = Shortcuts::new(catalogue.manifests(), choices.shortcuts());
        let modules = ModulesPage::new(choices, program.off.clone());
        let start = layouts.start().and_then(|name| layouts.get(name)).cloned();
        let panels = catalogue.manifests().flat_map(|m| &m.contributes.panels);
        // Only new panels, since the user may have closed the others.
        let is_new = |id: &str| !layout.iter().chain(&start).any(|layout| layout.knows(id));
        let open = panels.filter(|panel| panel.open && is_new(&panel.id));
        let open: Vec<String> = open.map(|panel| panel.id.clone()).collect();
        // The last ones come first, since a title can have changed after a layout was saved.
        let titles = layout.iter().chain(layouts.all()).map(Layout::titles);
        let titles: Vec<_> = titles.cloned().collect();
        let main_window = start.as_ref().or(layout.as_ref()).map(Layout::main_window);
        let is_away = |id: &str| catalogue.unused_panel_info(id).is_some();
        let known = layout.iter().flat_map(Layout::known);
        let known_away = known.filter(|id| is_away(id)).cloned().collect();
        let of_away = titles.iter().rev().flat_map(|titles| titles.iter());
        let of_away = of_away.filter(|(id, _)| is_away(id));
        let titles_away = of_away.map(|(id, title)| (id.clone(), title.clone()));
        let titles_away = titles_away.collect();
        let restored = layout.map(|layout| layout.restore(|id| has_tab(&catalogue, id), is_away));
        let Restored {
            dock,
            positions,
            strip,
            away,
            without_place,
        } = restored.unwrap_or_default();
        let open_before = dock.iter_all_tabs().map(|(_, id)| id).chain(strip.panels());
        let in_layouts = layouts.all().flat_map(Layout::panels);
        let all: BTreeSet<&String> = open_before.chain(in_layouts).collect();
        let is_of_module = |id: &&String| catalogue.panel_info(id).is_some();
        for id in all.into_iter().filter(is_of_module) {
            let title = titles.iter().find_map(|titles| titles.get(id));
            catalogue.restore_panel(id, title.map_or("", String::as_str));
        }
        let mut menus = Menus::new(&catalogue);
        menus.set_layouts(layouts.names());
        menus.set_recent(recent.paths());
        let mut shell = Self {
            menus,
            shortcuts,
            main_window: MainWindow::new(main_window.unwrap_or_default()),
            dock,
            strip,
            away,
            known_away,
            titles_away,
            layouts,
            hidden: BTreeSet::new(),
            positions: Some(positions),
            placed_in: None,
            panels: Panels {
                catalogue,
                created: HashMap::new(),
                properties: Properties::default(),
                to_close: Vec::new(),
                to_minimize: None,
            },
            slow: BTreeSet::new(),
            slow_frame: SLOW_FRAME,
            files_held: false,
            program,
            state,
            save_at: None,
            appearance: appearance.unwrap_or_else(|| Appearance::of(ctx)),
            #[cfg(target_os = "linux")]
            system_theme: None,
            options: Options::new(modules),
            documentation: Documentation::default(),
            window_frame: MarginF32::ZERO,
            question: None,
            selection_menu: None,
            search: None,
            about: None,
            shortcuts_window: None,
            layouts_window: None,
            text_command: None,
            found: None,
            asked: HashMap::new(),
            file_dialogs: HashMap::new(),
            files: Files {
                recent,
                ..Files::default()
            },
            notices: Notices::default(),
            last_focused: None,
            last_tab: None,
            return_to: None,
            closing: Vec::new(),
            may_close: false,
            was_drawn: false,
        };
        if let Some(start) = start {
            shell.arrange(start);
        }
        for panel_id in without_place.into_iter().chain(open) {
            // It can be in the layout all the same, if that was edited by hand.
            if shell.dock.find_tab(&panel_id).is_none() && !shell.strip.contains(&panel_id) {
                shell.open_tab(panel_id);
            }
        }
        shell
    }

    /// Uses this if winit does not know whether the desktop is light or dark.
    #[cfg(target_os = "linux")]
    pub(crate) fn follow_system_theme(mut self, theme: SystemTheme) -> Self {
        self.system_theme = Some(theme);
        self
    }

    /// Saves the layout, the shell's own options and the state of all loaded modules.
    pub(crate) fn save(&mut self) {
        self.save_at = None;
        let Some(state) = &self.state else {
            return;
        };
        self.panels.catalogue.save();
        for (file, contents) in [
            (LAYOUT_FILE, self.layout().encode()),
            (APPEARANCE_FILE, self.appearance.encode()),
        ] {
            if let Err(error) = write(state, file, contents) {
                error!("could not save {file}: {error}");
            }
        }
    }

    /// Describes what is there now.
    fn layout(&self) -> Layout {
        let catalogue = &self.panels.catalogue;
        let known = catalogue.manifests().flat_map(|m| &m.contributes.panels);
        let known = known.map(|panel| &panel.id).chain(&self.known_away);
        let open = self.open_panels();
        // Those of hidden copies can change too.
        let all = open.chain(self.layouts.all().flat_map(Layout::panels));
        let titles = all.filter_map(|id| Some((id.clone(), catalogue.own_title(id)?)));
        let titles = titles.chain(self.titles_away.clone());
        Layout::of(
            self.main_window.size().clone(),
            &self.dock,
            &self.strip,
            self.away.clone(),
            self.window_frame,
            known.cloned().collect(),
            titles.collect(),
        )
    }

    /// Saves the layouts that have a name.
    fn save_layouts(&self) -> Result<(), String> {
        let Some(state) = &self.state else {
            return Ok(());
        };
        write(state, LAYOUTS_FILE, self.layouts.encode())
            .inspect_err(|error| error!("could not save {LAYOUTS_FILE}: {error}"))
    }

    /// Shows the files that were opened last in the menu, and saves them.
    fn recent_changed(&mut self) {
        self.menus.set_recent(self.files.recent.paths());
        let Some(state) = &self.state else {
            return;
        };
        if let Err(error) = write(state, RECENT_FILE, self.files.recent.encode()) {
            error!("could not save {RECENT_FILE}: {error}");
        }
    }

    /// Saves what the user wants of the modules, if that has just changed. The page says if it is not possible.
    fn save_module_choices(&mut self) {
        let Some(choices) = self.options.modules.take_changed() else {
            return;
        };
        let manifests = self.panels.catalogue.manifests();
        self.shortcuts = Shortcuts::new(manifests, choices.shortcuts());
        let Some(state) = &self.state else {
            return;
        };
        let saved = write(state, MODULES_FILE, choices.encode());
        let saved = saved.inspect_err(|error| error!("could not save {MODULES_FILE}: {error}"));
        self.options.modules.set_error(saved.err());
    }

    /// Saves some time after the user did something, so that a crash can't lose much.
    fn save_later(&mut self, ctx: &Context, resized: bool) {
        if self.state.is_none() {
            return;
        }
        let (now, changed) = ctx.input(|input| {
            // Moving the pointer changes nothing.
            let changes =
                |event: &Event| !matches!(event, Event::PointerMoved(_) | Event::PointerGone);
            let has_files = !input.raw.dropped_files.is_empty();
            (
                input.time,
                resized || has_files || input.events.iter().any(changes),
            )
        });
        if changed && self.save_at.is_none() {
            self.save_at = Some(now + SAVE_DELAY);
        }
        let Some(save_at) = self.save_at else {
            return;
        };
        if now >= save_at {
            self.save();
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(save_at - now));
        }
    }

    /// Draws one frame. Kept apart from [`App`] so that tests can call it without a window.
    pub(crate) fn draw(&mut self, ui: &mut Ui) {
        let resized = self.main_window.follow(ui.ctx());
        // Taken out of the input before any panel sees it, also while nothing can have the keyboard.
        let shift_f6 = ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::F6));
        let f6 = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F6));
        // What is shown over everything else comes first.
        if self.question.is_some() {
            self.search = None;
            self.about = None;
            self.shortcuts_window = None;
            self.layouts_window = None;
        }
        let is_free = self.is_free();
        if (f6 || shift_f6) && is_free {
            self.move_focus(ui.ctx(), shift_f6);
        }
        let focused = self.focused(ui.ctx());
        if focused.is_some() {
            self.last_focused.clone_from(&focused);
            if focused.as_deref() != self.options.page() {
                self.last_tab.clone_from(&focused);
            }
        }
        if let Some((command, panel_id)) = self.text_command.take()
            && focused.as_ref() == Some(&panel_id)
        {
            command.send(ui.ctx());
        }
        let mut pressed = Vec::new();
        if is_free {
            let offered = self.offered(focused.as_deref());
            let panel = focused.as_deref().and_then(|panel_id| self.panel(panel_id));
            let taken = panel.map_or(&[][..], Panel::taken_keys);
            let shortcuts = &self.shortcuts;
            pressed = ui.input_mut(|input| shortcuts.take(&mut input.events, &offered, taken));
        }
        if self.menus.is_open() {
            let is_left = self.menus.has_focus() && focused.is_some();
            // Otherwise a menu would stay open over what the command shows, or over the panel that has the keyboard after
            // F6 or Tab.
            if !pressed.is_empty() || is_left || !is_free {
                Popup::close_all(ui.ctx());
            }
            // The same key closes them.
            pressed.retain(|action| *action != Action::OpenMenus);
        }
        if let Some(menu) = &self.selection_menu
            && (!pressed.is_empty() || !is_free)
        {
            menu.close(ui.ctx());
            pressed.retain(|a| !matches!(a, Action::OpenMenus | Action::OpenSelectionMenu));
        }
        let mut to_close = mem::take(&mut self.panels.to_close);
        if self.question.is_none() {
            // Otherwise it would take the place of another question.
            to_close.extend(self.panels.catalogue.take_panels_to_close());
        }
        self.close_tabs(ui.ctx(), to_close);
        self.finish_tabs();
        let problems = self.problems(ui.ctx());
        let bar = egui::Panel::top("menu bar");
        let current = self.current();
        let possible = self.possible(current.as_deref());
        let catalogue = &self.panels.catalogue;
        let can_run = |action: &Action| possible.can_run(catalogue, action);
        let menus = bar.show(ui, |ui| {
            self.menus.show(ui, &problems, &self.shortcuts, &can_run)
        });
        let menus = menus.inner;
        self.show_status(ui);
        let wanted = self.show_strip(ui);
        self.panels.catalogue.find_dragged_files();
        self.draw_panels(ui);
        let catalogue = &self.panels.catalogue;
        if self.options.show(ui.ctx(), catalogue, &self.shortcuts) {
            self.return_to.clone_from(&self.last_tab);
            ui.ctx().request_repaint();
        }
        self.save_module_choices();
        if self.documentation.show(ui.ctx(), &self.panels.catalogue) {
            self.return_to.clone_from(&self.last_tab);
            ui.ctx().request_repaint();
        }
        self.appearance = Appearance::of(ui.ctx());
        self.panels.catalogue.show_drag();
        if let Some(place) = ui.ctx().pointer_interact_pos() {
            self.take_selection_menu(place);
        }
        self.take_text_menu();
        // All of this comes last because egui takes the focus from a panel that is drawn in the same
        // frame as a click elsewhere, such as one on the menu. A panel also has to see first what was typed before a
        // shortcut.
        for action in pressed {
            self.run(ui.ctx(), &action, focused.as_deref());
        }
        let menu = self.show_selection_menu(ui.ctx());
        let found = self.found.take();
        if (menus.left || menu.left || found.is_some())
            && is_free
            && focused.is_none()
            && let Some(panel_id) = &current
        {
            // The command may still lead to another one.
            self.show_panel(ui.ctx(), panel_id);
        }
        if let Some(panel_id) = wanted {
            self.show_panel(ui.ctx(), &panel_id);
        }
        for action in menus.chosen.into_iter().chain(menu.chosen).chain(found) {
            self.run(ui.ctx(), &action, current.as_deref());
        }
        self.panels.catalogue.deliver_changes();
        // A panel would take the keyboard from what is shown over everything else, so it waits.
        if self.is_free() {
            let return_to = self.return_to.take();
            // The tab or the window with options may be gone by now.
            let return_to = return_to.filter(|id| self.is_visible(id)).into_iter();
            // Modules can run commands too, whenever they are called.
            for panel_id in return_to.chain(self.panels.catalogue.take_panels_to_show()) {
                self.show_panel(ui.ctx(), &panel_id);
            }
        }
        self.ask(ui.ctx());
        self.search_commands(ui.ctx(), current.clone());
        self.show_about(ui.ctx(), current.clone());
        self.show_shortcuts(ui.ctx(), current.clone());
        self.show_layouts(ui.ctx(), current);
        self.show_questions(ui.ctx());
        self.find_slow_panels(ui.ctx());
        self.save_later(ui.ctx(), resized);
        if !self.was_drawn {
            self.was_drawn = true;
            if self.panels.catalogue.has_module_to_start() {
                ui.ctx().request_repaint();
            }
        }
    }

    /// Whether nothing is shown over everything else.
    fn is_free(&self) -> bool {
        self.question.is_none()
            && self.search.is_none()
            && self.about.is_none()
            && self.shortcuts_window.is_none()
            && self.layouts_window.is_none()
    }

    /// Shows what the program is, if the user wants that. `current` is the panel that the user works in.
    fn show_about(&mut self, ctx: &Context, current: Option<String>) {
        let Some(about) = &mut self.about else {
            return;
        };
        let state = self.state.as_ref().map(StateDir::path);
        if about.show(ctx, &self.program, &self.panels.catalogue, state) {
            self.about = None;
            self.return_to = current;
            ctx.request_repaint();
        }
    }

    /// Lists the shortcuts, if the user wants that. `current` is the panel that the user works in.
    fn show_shortcuts(&mut self, ctx: &Context, current: Option<String>) {
        let Some(window) = &mut self.shortcuts_window else {
            return;
        };
        if window.show(ctx) {
            self.shortcuts_window = None;
            self.return_to = current;
            ctx.request_repaint();
        }
    }

    /// Shows the search for commands, if it is open. `current` is the panel that the user works in.
    fn search_commands(&mut self, ctx: &Context, current: Option<String>) {
        let outcome = self.search.as_mut().and_then(|search| search.show(ctx));
        match outcome {
            None => return,
            Some(Outcome::Cancelled) => self.return_to = current,
            Some(Outcome::Chosen(action)) => self.found = Some(action),
        }
        self.search = None;
        ctx.request_repaint();
    }

    /// What can be done now. `current` is the panel that the user works in.
    fn possible(&self, current: Option<&str>) -> Possible {
        Possible {
            offered: self.offered(current),
            in_tab: self.is_in_tab(current),
            zoom: Zoom::ALL
                .into_iter()
                .filter(|zoom| self.appearance.can_zoom(*zoom))
                .collect(),
            can_close: self.used_tab().is_some(),
            can_open: self.panels.catalogue.file_kinds().next().is_some(),
            has_recent: !self.files.recent.is_empty(),
            can_copy: current.is_some(),
            has_text_field: current
                .and_then(|panel_id| self.panel(panel_id))
                .is_some_and(Panel::has_text_field),
        }
    }

    /// What a module draws in a tab, or its page in the options. `None` if it does not work.
    fn panel(&self, panel_id: &str) -> Option<&Panel> {
        if self.options.page() == Some(panel_id) {
            return self.options.created().get(panel_id)?.as_ref().ok();
        }
        self.panels.created(panel_id)
    }

    /// The standard commands that a panel can do at the moment.
    fn offered(&self, panel_id: Option<&str>) -> Vec<Standard> {
        let Some(panel_id) = panel_id else {
            return Vec::new();
        };
        let catalogue = &self.panels.catalogue;
        let mut offered = Standard::ALL.to_vec();
        offered.retain(|standard| match standard.command() {
            Some(command) => catalogue.can_run_in_panel(panel_id, command),
            None => catalogue.is_modified(panel_id),
        });
        offered
    }

    /// The panel or settings page that the user works in. Menus and the search for commands take the focus from it, but
    /// are for this one.
    fn current(&self) -> Option<String> {
        self.last_focused.clone().filter(|id| self.is_visible(id))
    }

    /// Whether the panel or settings page is open, and not behind another one.
    fn is_visible(&self, panel_id: &str) -> bool {
        if self.options.page() == Some(panel_id) {
            return true;
        }
        let path = self.dock.find_tab_from(|id| id == panel_id);
        path.is_some_and(|path| {
            let leaf = self.dock.leaf(path.node_path());
            leaf.is_ok_and(|leaf| leaf.active == path.tab)
        })
    }

    /// Whether this is a panel with a tab. Settings pages have none.
    fn is_in_tab(&self, panel_id: Option<&str>) -> bool {
        panel_id.is_some_and(|panel_id| self.dock.find_tab_from(|id| id == panel_id).is_some())
    }

    /// The tab that the user has clicked or gone to last, by the ID of its panel. Its panel may not have the keyboard.
    /// After the start there is none yet, unless only one can be seen.
    fn used_tab(&self) -> Option<&String> {
        let mut leaves = self.dock.iter_leaves().map(|(place, _)| place);
        let only = leaves.next().filter(|_| leaves.next().is_none());
        let leaf = self.dock.leaf(self.dock.focused_leaf().or(only)?).ok()?;
        leaf.tabs().get(leaf.active.0)
    }

    /// Does what the user wants. Standard commands are for the panel `current`, and so is minimizing.
    fn run(&mut self, ctx: &Context, action: &Action, current: Option<&str>) {
        let catalogue = &self.panels.catalogue;
        match action {
            Action::ShowPanel(panel_id) => self.show_panel(ctx, panel_id),
            Action::OpenMenus => {
                self.menus.open();
                ctx.request_repaint();
            }
            Action::OpenSelectionMenu => {
                if let Some(panel_id) = current.and_then(|id| self.panels.content(id))
                    && let Some(corner) = self.panel_corner(panel_id)
                    && catalogue.open_context_menu(panel_id)
                {
                    self.take_selection_menu(corner + MENU_OFFSET);
                }
            }
            Action::OpenFile => {
                self.files.wants_dialog = catalogue.file_kinds().next().is_some();
                // A menu took the focus.
                self.return_to = current.map(str::to_owned);
                ctx.request_repaint();
            }
            Action::OpenRecent(path) => {
                // If it opens, its panel comes after this one.
                self.return_to = current.map(str::to_owned);
                self.open_file(path);
                ctx.request_repaint();
            }
            Action::ClearRecent => {
                self.files.recent.clear();
                self.recent_changed();
                self.return_to = current.map(str::to_owned);
                ctx.request_repaint();
            }
            Action::ShowOptions => {
                self.options.open();
                ctx.request_repaint();
            }
            Action::ShowDocumentation => {
                self.documentation.open();
                ctx.request_repaint();
            }
            Action::ShowModules => {
                self.options.open_modules();
                ctx.request_repaint();
            }
            Action::Text(command) => {
                if let Some(panel_id) = current {
                    self.text_command = Some((*command, panel_id.to_owned()));
                    self.show_panel(ctx, panel_id);
                }
            }
            Action::CloseTab => {
                // Someone who uses the window with options or documentation does not think of a tab.
                let in_options = self.options.has_focus() || self.options.is_page_focused(ctx);
                let is_elsewhere = in_options || self.documentation.has_focus();
                if let Some(panel_id) = self.used_tab().filter(|_| !is_elsewhere) {
                    self.close_tabs(ctx, vec![panel_id.clone()]);
                }
            }
            // As with the button of the window, the question about changes comes in the next frame.
            Action::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Action::Minimize => {
                if let Some(panel_id) = current {
                    self.minimize(ctx, panel_id);
                }
            }
            Action::UseLayout(name) => self.use_layout(ctx, name),
            Action::ManageLayouts => self.layouts_window = Some(LayoutsWindow::new(&self.layouts)),
            Action::ResetLayout => self.reset_layout(ctx),
            Action::Zoom(zoom) => {
                zoom.apply(ctx);
                self.return_to = current.map(str::to_owned);
            }
            Action::FullScreen => {
                let is_full = ctx.input(|input| input.viewport().fullscreen == Some(true));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_full));
                self.return_to = current.map(str::to_owned);
            }
            Action::ShowShortcuts => {
                let window = ShortcutsWindow::new(ctx, catalogue, &self.shortcuts);
                self.shortcuts_window = Some(window);
            }
            Action::ShowAbout => self.about = Some(About::new(ctx, &self.program)),
            Action::NextPanel => self.move_focus(ctx, false),
            Action::PreviousPanel => self.move_focus(ctx, true),
            Action::FindCommand => {
                let possible = self.possible(self.current().as_deref());
                let can_run = |action: &Action| possible.can_run(catalogue, action);
                let layouts = self.layouts.names();
                let recent = self.files.recent.paths();
                let keys = &self.shortcuts;
                let search = CommandSearch::new(ctx, catalogue, layouts, recent, keys, &can_run);
                self.search = Some(search);
            }
            Action::RunCommand(command_id) => {
                // It came from a shortcut, and its menu item would be disabled.
                if !catalogue.can_run_command(command_id) {
                    return;
                }
                // The catalogue lists a failure as a problem, which the menu bar shows.
                if let Err(error) = catalogue.run_command(command_id) {
                    error!("the command {command_id} failed: {error}");
                }
            }
            Action::Standard(standard) => {
                let Some(panel_id) = current else {
                    return;
                };
                let result = match standard.command() {
                    Some(command) => catalogue.run_in_panel(panel_id, command),
                    None => catalogue.save_panel(panel_id),
                };
                if let Err(error) = result {
                    catalogue.notify(panel_id, NoticeLevel::Warning, error.to_string());
                }
                // A menu took the focus.
                self.show_panel(ctx, panel_id);
            }
        }
    }

    /// The corner of a panel or settings page in the window. `None` if it does not work.
    fn panel_corner(&self, panel_id: &str) -> Option<Pos2> {
        let mut panels = self.panels.created.iter().chain(self.options.created());
        let (_, panel) = panels.find(|(id, _)| *id == panel_id)?;
        Some(panel.as_ref().ok()?.rect()?.min)
    }

    /// Takes over the menu for what is selected, if the modules have a new one.
    fn take_selection_menu(&mut self, place: Pos2) {
        let Some(menu) = self.panels.catalogue.context_menu() else {
            return;
        };
        let shown = self.selection_menu.as_ref().map(SelectionMenu::id);
        if shown != Some(Some(menu.id)) {
            self.selection_menu = Some(SelectionMenu::new(&menu, place));
        }
    }

    /// Opens a menu if the user has clicked in a text field with the right button. One that a module wants goes first.
    fn take_text_menu(&mut self) {
        let pages = self.options.created_mut().values_mut();
        let panels = self.panels.created.values_mut().chain(pages);
        // All of them, so that none has an old one.
        let places = panels.filter_map(|panel| panel.as_mut().ok()?.take_text_menu());
        if let Some(place) = places.last()
            && self.panels.catalogue.context_menu().is_none()
        {
            self.selection_menu = Some(SelectionMenu::for_text(place));
        }
    }

    /// Shows the menu for what is selected, if there is one. Returns what was done in it.
    fn show_selection_menu(&mut self, ctx: &Context) -> MenuOutput {
        let possible = self.possible(self.current().as_deref());
        let Some(menu) = &mut self.selection_menu else {
            return MenuOutput::default();
        };
        let catalogue = &self.panels.catalogue;
        if catalogue.context_menu().map(|menu| menu.id) != menu.id() {
            // Something else is selected now, or its module has failed.
            menu.close(ctx);
        }
        let commands = Commands {
            shortcuts: &self.shortcuts,
            can_run: &|action| possible.can_run(catalogue, action),
        };
        let Some(output) = menu.show(ctx, &commands) else {
            return MenuOutput::default();
        };
        self.selection_menu = None;
        catalogue.close_context_menu();
        ctx.request_repaint();
        output
    }

    /// Shows the status bar, and what modules want to tell the user. Call it before the panels are drawn: a click
    /// takes the focus from them.
    fn show_status(&mut self, ui: &mut Ui) {
        let focused = self.focused(ui.ctx());
        let catalogue = &self.panels.catalogue;
        let cancelled =
            status_bar::show(ui, catalogue.status_text().as_deref(), &catalogue.tasks());
        if let Some(id) = cancelled {
            catalogue.cancel_task(id);
        }
        let over = self.notices.show(ui.ctx(), &catalogue.notices());
        for id in over.closed.iter().chain(&over.expired) {
            catalogue.close_notice(*id);
            ui.ctx().request_repaint();
        }
        if (cancelled.is_some() || over.closed.is_some()) && focused.is_some() {
            // The user goes on where they were.
            self.return_to = focused;
        }
    }

    /// Closes tabs, and asks first if changes would be lost with them.
    fn close_tabs(&mut self, ctx: &Context, panel_ids: Vec<String>) {
        if panel_ids.is_empty() {
            return;
        }
        let closing = Closing::Tabs(panel_ids);
        let modified = self.modified(&closing);
        if modified.is_empty() {
            self.finish_closing(ctx, closing);
            return;
        }
        let return_to = if let [panel_id] = &modified[..] {
            // So that the user sees what the question is about.
            self.show_panel(ctx, panel_id);
            Some(panel_id.clone())
        } else {
            self.focused(ctx)
        };
        self.question = Some(Question::new(closing, modified, return_to));
    }

    /// The panel or settings page with the keyboard focus, by ID.
    fn focused(&self, ctx: &Context) -> Option<String> {
        if self.options.is_page_focused(ctx) {
            return self.options.page().map(str::to_owned);
        }
        let mut tabs = self.dock.iter_all_tabs().map(|(_, id)| id);
        tabs.find(|id| self.panels.has_focus(id, ctx)).cloned()
    }

    /// The panels whose changes would be lost, by ID.
    fn modified(&self, closing: &Closing) -> Vec<String> {
        let mut modified = self.panels.catalogue.modified_panels();
        if let Closing::Tabs(tabs) = closing {
            // A panel that exists once keeps its content when its tab closes.
            modified.retain(|id| tabs.contains(id) && self.panels.is_copy(id));
        }
        modified
    }

    fn finish_closing(&mut self, ctx: &Context, closing: Closing) {
        ctx.request_repaint();
        match closing {
            Closing::Tabs(tabs) => self.closing = tabs,
            Closing::Shell => {
                self.may_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Closes the tabs that can close now. Call it before anything is drawn.
    fn finish_tabs(&mut self) {
        for panel_id in mem::take(&mut self.closing) {
            if let Some(path) = self.dock.find_tab(&panel_id) {
                let was_used = self.used_tab() == Some(&panel_id);
                self.dock.remove_tab(path);
                if was_used {
                    self.return_to = self.next_tab(path.node_path());
                }
            }
            self.strip.retain(&mut |id| *id != panel_id);
            if !self.panels.is_copy(&panel_id) {
                continue;
            }
            if self.layouts.contain(&panel_id) {
                if !self.panels.catalogue.is_modified(&panel_id) {
                    self.hidden.insert(panel_id);
                    continue;
                }
                // The user has discarded the changes, and they can't be taken out of the copy.
                self.layouts.forget(&panel_id);
                // If that fails, the log has the reason. The copy is empty then when a layout brings it back.
                let _ = self.save_layouts();
            }
            self.hidden.remove(&panel_id);
            self.panels.catalogue.close_panel(&panel_id);
            self.panels.created.remove(&panel_id);
        }
    }

    /// The tab to go on with after one was closed in `place`: the one that shows there now, or else the first that can be
    /// seen.
    fn next_tab(&self, place: NodePath) -> Option<String> {
        let here = self.dock.leaf(place).ok();
        let mut leaves = here
            .into_iter()
            .chain(self.dock.iter_leaves().map(|(_, leaf)| leaf));
        leaves.find_map(|leaf| leaf.tabs().get(leaf.active.0).cloned())
    }

    /// Call it before every frame, and also when nothing is drawn because the window can't be seen.
    pub(crate) fn before_frame(&mut self, ctx: &Context) {
        self.follow_close(ctx);
        // The window comes first, and then one module at a time, so that it never stands still for long.
        if self.was_drawn && self.panels.catalogue.start_next() {
            ctx.request_repaint();
        }
        self.panels.catalogue.deliver_changes();
    }

    /// Keeps the window open if it is about to close and changes would be lost with it. The question follows.
    fn follow_close(&mut self, ctx: &Context) {
        if self.may_close || !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        let modified = self.modified(&Closing::Shell);
        if modified.is_empty() {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        ctx.request_repaint();
        let return_to = match &self.question {
            Some(question) if question.closing == Closing::Shell => return,
            Some(question) => question.return_to.clone(),
            None => self.focused(ctx),
        };
        self.question = Some(Question::new(Closing::Shell, modified, return_to));
    }

    /// Shows the question, if there is one, and does what the user wants.
    fn ask(&mut self, ctx: &Context) {
        let Some(mut question) = self.question.take() else {
            return;
        };
        let modified = self.modified(&question.closing);
        if modified.is_empty() {
            self.finish_question(ctx, question);
            return;
        }
        let titles = modified
            .iter()
            .map(|id| self.panels.catalogue.panel_title(id));
        let titles: Vec<String> = titles.collect();
        match question.show(ctx, &titles) {
            None => self.question = Some(question),
            Some(Answer::Discard) => self.finish_closing(ctx, question.closing),
            Some(Answer::Cancel) => {
                self.return_to = question.return_to;
                ctx.request_repaint();
            }
            Some(Answer::Save) => {
                let errors = modified.iter().filter_map(|id| {
                    let error = self.panels.catalogue.save_panel(id).err()?;
                    Some(error.to_string())
                });
                let errors: Vec<String> = errors.collect();
                if self.modified(&question.closing).is_empty() {
                    self.finish_question(ctx, question);
                    return;
                }
                question.problem = Some(if errors.is_empty() {
                    "They are not saved yet.".to_owned()
                } else {
                    errors.join("\n")
                });
                self.question = Some(question);
                ctx.request_repaint();
            }
        }
    }

    /// Shows what modules ask. Unlike with [`Shell::ask`], everything else can be used meanwhile.
    fn show_questions(&mut self, ctx: &Context) {
        let dialogs = self.panels.catalogue.dialogs();
        let focused = self.focused(ctx);
        let no_other = self.is_free();
        let is_open = |id: &u64| dialogs.iter().any(|dialog| dialog.id == *id);
        // Those of modules that failed.
        for (_, asked) in self.asked.extract_if(|id, _| !is_open(id)) {
            self.return_to = asked.return_to().or(self.return_to.take());
        }
        for (place, dialog) in dialogs.iter().enumerate() {
            let DialogContent::Question { text, buttons } = &dialog.content else {
                continue;
            };
            // Someone who types into a panel of another module should not click a button by accident.
            let content = focused.as_deref().and_then(|id| self.panels.content(id));
            let is_free = content.is_none_or(|id| {
                let mut manifests = self.panels.catalogue.manifests();
                let module = manifests.find(|manifest| manifest.id == dialog.module);
                module.is_some_and(|module| {
                    let contributes = &module.contributes;
                    contributes.panels.iter().any(|panel| panel.describes(id))
                        || contributes.settings.iter().any(|page| page.id == id)
                        || contributes.properties.iter().any(|page| page.id == id)
                })
            });
            let asked = self.asked.entry(dialog.id).or_default();
            asked.follow_focus(focused.as_ref(), is_free && no_other);
            if let Some(choice) = asked.show(ctx, dialog, text, buttons, place) {
                let asked = self.asked.remove(&dialog.id);
                self.return_to = asked.and_then(|asked| asked.return_to());
                self.panels.catalogue.answer_dialog(dialog.id, choice);
            }
        }
    }

    /// Opens the system's dialogs that modules want, closes those of modules that failed, and passes on what the
    /// user chose. Does the same for the shell's own dialog. Call it before every frame, also when nothing is drawn.
    fn follow_file_dialogs(&mut self, open: impl Fn(&str, &DialogContent) -> FileDialog) {
        self.follow_own_dialog(&open);
        let catalogue = &self.panels.catalogue;
        let answered = self.file_dialogs.iter();
        let answered = answered.filter_map(|(id, dialog)| Some((*id, dialog.choice()?)));
        for (id, choice) in answered.collect::<Vec<_>>() {
            self.file_dialogs.remove(&id);
            catalogue.answer_dialog(id, choice);
        }
        let dialogs = catalogue.dialogs();
        self.file_dialogs
            .retain(|id, _| dialogs.iter().any(|dialog| dialog.id == *id));
        for dialog in dialogs {
            if !matches!(dialog.content, DialogContent::Question { .. }) {
                let open = || open(&dialog.title, &dialog.content);
                self.file_dialogs.entry(dialog.id).or_insert_with(open);
            }
        }
    }

    /// Lets the user choose a file, and opens that.
    fn follow_own_dialog(&mut self, open: impl Fn(&str, &DialogContent) -> FileDialog) {
        if mem::take(&mut self.files.wants_dialog) && self.files.dialog.is_none() {
            let content = files::dialog(&self.panels.catalogue);
            self.files.dialog = Some(open("Open a file", &content));
        }
        let Some(choice) = self.files.dialog.as_ref().and_then(FileDialog::choice) else {
            return;
        };
        self.files.dialog = None;
        match choice {
            DialogChoice::File(path) => self.open_file(&path),
            DialogChoice::NotShown(reason) => {
                let text = format!("No file can be chosen: {reason}.");
                let catalogue = &self.panels.catalogue;
                catalogue.notify_from_shell(NoticeLevel::Warning, text);
            }
            _ => {}
        }
    }

    /// Has a module open a file. Says why if that is not possible.
    fn open_file(&mut self, path: &Path) {
        let catalogue = &self.panels.catalogue;
        match catalogue.open_file(path) {
            Ok(()) => self.files.recent.add(path),
            Err(error) => {
                let text = format!("{} was not opened: {error}.", path.display());
                catalogue.notify_from_shell(NoticeLevel::Warning, text);
                if path.exists() {
                    return;
                }
                self.files.recent.remove(path);
            }
        }
        self.recent_changed();
    }

    /// Goes on when no panel has changes any more.
    fn finish_question(&mut self, ctx: &Context, question: Question) {
        let catalogue = &self.panels.catalogue;
        if question
            .panels
            .iter()
            .any(|id| catalogue.has_lost_changes(id))
        {
            // They are not saved: a module has failed. The user should see that, so nothing closes by itself.
            ctx.request_repaint();
            return;
        }
        self.finish_closing(ctx, question.closing);
    }

    /// What the user should know, as text.
    fn problems(&self, ctx: &Context) -> Vec<String> {
        let problems = self.panels.catalogue.problems();
        let mut problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
        problems.extend(self.shortcuts.problems(ctx));
        for panel_id in &self.slow {
            let title = self.panels.title(panel_id);
            let content = self.panels.content(panel_id).unwrap_or(panel_id);
            let time = self.panels.frame_time(panel_id).unwrap_or_default();
            problems.push(format!(
                "The panel \"{title}\" ({content}) is often slow, which holds up the whole window. One in \
                 four of its last frames took {:.0} ms or more.",
                time.as_secs_f64() * 1000.0
            ));
        }
        problems
    }

    /// Updates the list of slow panels.
    fn find_slow_panels(&mut self, ctx: &Context) {
        let is_slow = |id: &String| {
            // A panel stays on the list until it is clearly faster, so that the menu does not flicker.
            let limit = if self.slow.contains(id) {
                self.slow_frame / 2
            } else {
                self.slow_frame
            };
            self.panels.frame_time(id).is_some_and(|time| time > limit)
        };
        let tabs = self.dock.iter_all_tabs().map(|(_, id)| id);
        let slow: BTreeSet<String> = tabs.filter(|id| is_slow(id)).cloned().collect();
        if slow != self.slow {
            self.slow = slow;
            // The menu bar was drawn already.
            ctx.request_repaint();
        }
    }

    /// Tells egui where the pointer is while files are dragged to the window. The system does not, and egui
    /// would go by an old position. `find` returns the place in the window.
    fn follow_files(
        &mut self,
        ctx: &Context,
        input: &mut RawInput,
        find: impl Fn(&Context, &RawInput) -> Option<Pos2>,
    ) {
        let held = !input.hovered_files.is_empty();
        let were_held = mem::replace(&mut self.files_held, held);
        let pos = if held || !input.dropped_files.is_empty() {
            find(ctx, input)
        } else if were_held {
            // They were dragged out of the window again.
            None
        } else {
            return;
        };
        if pos != ctx.pointer_latest_pos() {
            let event = pos.map_or(Event::PointerGone, Event::PointerMoved);
            input.events.push(event);
        }
    }

    fn draw_panels(&mut self, ui: &mut Ui) {
        if self.dock.iter_all_tabs().next().is_none() {
            let mut manifests = self.panels.catalogue.manifests();
            let message = if manifests.next().is_none() {
                "There are no modules."
            } else if self.strip.panels().next().is_some() {
                "All panels are minimized. A click on a name below brings one back."
            } else {
                "No panel is open. The View menu lists them."
            };
            CentralPanel::default().show(ui, |ui| ui.weak(message));
            return;
        }
        self.window_frame = egui::Frame::window(ui.style()).total_margin();
        DockArea::new(&mut self.dock)
            .style(dock_style(ui))
            .show_leaf_close_all_buttons(false)
            // egui_dock would minimize a window to its title. The strip is for that.
            .secondary_button_on_modifier(false)
            .secondary_button_context_menu(false)
            .show_inside(ui, &mut self.panels);
        self.place_windows(ui.ctx());
        self.minimize_chosen(ui.ctx());
    }

    /// Shows the minimized panels, and returns the ID of the one that the user wants back. Call it before the panels are
    /// drawn, since it takes room from them.
    fn show_strip(&mut self, ui: &mut Ui) -> Option<String> {
        let wanted = self.strip.show(ui, |id| self.panels.title_with_mark(id));
        match wanted? {
            Wanted::Back(panel_id) => Some(panel_id),
            Wanted::Closed(panel_id) => {
                // Like a tab, in the next frame.
                self.panels.to_close.push(panel_id);
                ui.ctx().request_repaint();
                None
            }
        }
    }

    /// Puts away what the user has folded in this frame with the triangle beside the tabs, or chosen in the menu of a tab.
    fn minimize_chosen(&mut self, ctx: &Context) {
        let is_folded =
            |(path, leaf): (NodePath, &LeafNode<String>)| leaf.collapsed.then_some(path);
        let folded = self.dock.iter_leaves().find_map(is_folded);
        if let Some(path) = folded {
            self.minimize_tabs(ctx, path);
        }
        if let Some(panel_id) = self.panels.to_minimize.take() {
            self.minimize(ctx, &panel_id);
        }
    }

    /// Puts a panel into the strip, with the tabs beside it.
    fn minimize(&mut self, ctx: &Context, panel_id: &str) {
        if let Some(path) = self.dock.find_tab_from(|id| id == panel_id) {
            self.minimize_tabs(ctx, path.node_path());
        }
    }

    fn minimize_tabs(&mut self, ctx: &Context, path: NodePath) {
        if self.strip.minimize(&mut self.dock, path, self.window_frame) {
            ctx.request_repaint();
        }
    }

    /// Takes a panel out of the strip, and puts it where it was. Returns whether it was there.
    fn restore(&mut self, panel_id: &str) -> bool {
        let Some(minimized) = self.strip.take(panel_id) else {
            return false;
        };
        let positions = self.positions.take();
        // The others may have been moved since then.
        let positions = positions.filter(|_| !self.main_window.is_settled());
        let mut positions = positions.unwrap_or_default();
        let without_place = minimized.restore(&mut self.dock, &mut positions);
        positions.apply(&mut self.dock);
        self.positions = Some(positions);
        self.placed_in = None;
        for panel_id in without_place {
            self.open_tab(panel_id);
        }
        true
    }

    /// Puts restored windows back after the first frame, and again if the shell's window gets its size only later. Each
    /// time, egui has moved them so that they fit.
    fn place_windows(&mut self, ctx: &Context) {
        if self.placed_in.is_some() && self.main_window.is_settled() {
            self.positions = None;
        }
        let size = ctx.viewport_rect().size();
        if let Some(positions) = &self.positions
            && self.placed_in != Some(size)
        {
            positions.apply(&mut self.dock);
            self.placed_in = Some(size);
            ctx.request_repaint();
        }
    }

    /// Opens the panel's tab, or brings it to the front, and gives it the keyboard focus. Also for the pages of modules:
    /// in the window with options, or in the panel with properties.
    fn show_panel(&mut self, ctx: &Context, panel_id: &str) {
        if options::pages(&self.panels.catalogue).any(|page| page.id == panel_id) {
            self.options.open_page(panel_id);
            ctx.request_repaint();
            return;
        }
        let panel_id = if properties::is_page(&self.panels.catalogue, panel_id) {
            self.panels.properties.choose(panel_id);
            properties::PANEL
        } else {
            panel_id
        };
        let find = |dock: &DockState<String>| dock.find_tab_from(|id| id == panel_id);
        if find(&self.dock).is_none() && !self.restore(panel_id) {
            self.open_tab(panel_id.to_owned());
        }
        let Some(path) = find(&self.dock) else {
            return;
        };
        if let Err(error) = self.dock.set_active_tab(path) {
            error!("could not show the panel {panel_id}: {error}");
            return;
        }
        self.dock.set_focused_node_and_surface(path.node_path());
        if let Some(content) = self.panels.content(panel_id).map(str::to_owned)
            && let Ok(panel) = self.panels.get(&content)
        {
            panel.request_focus(ctx);
        }
        // The panel is drawn, and gets the focus, in the next frame.
        ctx.request_repaint();
    }

    /// Closes all panels that are not open from the start, opens the others, and puts them where their manifests want
    /// them. Copies of panels stay open, since closing one is for good. So do panels with changes that are not saved.
    fn reset_layout(&mut self, ctx: &Context) {
        let focused = self.current();
        let empty = Restored::default();
        let old = mem::replace(&mut self.dock, empty.dock);
        let strip = mem::replace(&mut self.strip, empty.strip);
        let catalogue = &self.panels.catalogue;
        let panels = catalogue.manifests().flat_map(|m| &m.contributes.panels);
        let open = panels.filter(|panel| panel.open).map(|panel| &panel.id);
        let mut open: Vec<String> = open.cloned().collect();
        for id in old.iter_all_tabs().map(|(_, id)| id).chain(strip.panels()) {
            let stays = self.panels.is_copy(id) || catalogue.is_modified(id);
            if stays && !open.contains(id) {
                open.push(id.clone());
            }
        }
        // The others open when their modules are back, if their manifests want that.
        self.away.retain(|away| is_copy_away(catalogue, away));
        self.known_away.clear();
        for panel_id in open {
            self.open_tab(panel_id);
        }
        // The new tabs are not placed like the old windows.
        self.positions = None;
        if let Some(panel_id) = focused.as_ref()
            && self.dock.find_tab(panel_id).is_some()
        {
            // Its tab may be behind another one now.
            self.show_panel(ctx, panel_id);
        } else {
            self.return_to = focused;
        }
        ctx.request_repaint();
    }

    /// The IDs of all panels that are open, also of those in the strip.
    fn open_panels(&self) -> impl Iterator<Item = &String> {
        let tabs = self.dock.iter_all_tabs().map(|(_, id)| id);
        tabs.chain(self.strip.panels())
    }

    /// Shows a saved layout.
    fn use_layout(&mut self, ctx: &Context, name: &str) {
        let Some(layout) = self.layouts.get(name).cloned() else {
            return;
        };
        let current = self.current();
        self.main_window.change(layout.main_window());
        self.arrange(layout);
        self.layouts.set_last(name);
        // If that fails, the log has the reason. Only the suggestion for the next name is lost.
        let _ = self.save_layouts();
        self.return_to = current;
        ctx.request_repaint();
    }

    /// Puts all panels where they are in `layout`. What would be lost otherwise goes to the strip.
    fn arrange(&mut self, layout: Layout) {
        let before: Vec<String> = self.open_panels().cloned().collect();
        let catalogue = &self.panels.catalogue;
        let is_away = |id: &str| catalogue.unused_panel_info(id).is_some();
        let restored = layout.restore(|id| has_tab(catalogue, id), is_away);
        self.dock = restored.dock;
        self.strip = restored.strip;
        for away in mem::replace(&mut self.away, restored.away) {
            let is_lost = is_copy_away(catalogue, &away) && !self.layouts.contain(&away.panel);
            if is_lost && !self.away.iter().any(|other| other.panel == away.panel) {
                self.away.push(away.minimized());
            }
        }
        self.positions = Some(restored.positions);
        self.placed_in = None;
        let open: BTreeSet<String> = self.open_panels().cloned().collect();
        self.hidden.retain(|id| !open.contains(id));
        for panel_id in restored.without_place {
            self.open_tab(panel_id);
        }
        self.keep(before);
    }

    /// Puts those of these panels into the strip that could not be found any more, or have changes that are not saved.
    fn keep(&mut self, panel_ids: Vec<String>) {
        for panel_id in panel_ids {
            let is_lost = self.panels.is_copy(&panel_id) && !self.layouts.contain(&panel_id);
            let is_modified = self.panels.catalogue.is_modified(&panel_id);
            if !is_lost && !is_modified {
                continue;
            }
            if self.open_panels().any(|id| *id == panel_id) {
                continue;
            }
            if is_lost && !is_modified && self.hidden.contains(&panel_id) {
                // The user has closed it already.
                self.closing.push(panel_id);
            } else {
                self.strip.add(panel_id);
            }
        }
    }

    /// Shows the list of saved layouts, if it is open. `current` is the panel that the user works in.
    fn show_layouts(&mut self, ctx: &Context, current: Option<String>) {
        let Some(window) = &mut self.layouts_window else {
            return;
        };
        let Some(wanted) = window.show(ctx, &self.layouts) else {
            return;
        };
        ctx.request_repaint();
        let (old, done) = match wanted {
            layouts_window::Wanted::Close => {
                self.layouts_window = None;
                self.return_to = current;
                return;
            }
            layouts_window::Wanted::Use(name) => {
                self.layouts_window = None;
                self.found = Some(Action::UseLayout(name));
                return;
            }
            layouts_window::Wanted::Save(name) => {
                let old = self.layouts.save(&name, self.layout());
                (old, format!("“{name}” is saved."))
            }
            layouts_window::Wanted::Delete(name) => {
                let old = self.layouts.delete(&name);
                (old, format!("“{name}” is deleted."))
            }
            layouts_window::Wanted::StartWith(name) => {
                self.layouts.set_start(name);
                (None, String::new())
            }
        };
        if let Some(old) = old {
            self.keep(old.panels().into_iter().cloned().collect());
        }
        self.menus.set_layouts(self.layouts.names());
        let result = self.save_layouts();
        let result = result.map_err(|error| format!("This could not be saved: {error}"));
        if let Some(window) = &mut self.layouts_window {
            window.result = Some(result.map(|()| done));
        }
    }

    /// Adds a tab where the manifest wants it: beside a tab that wants the same place, or else in a new
    /// part of the window.
    fn open_tab(&mut self, panel_id: String) {
        self.hidden.remove(&panel_id);
        let place = self.panels.dock(&panel_id);
        let panels = &self.panels;
        let same_place = |id: &String| panels.dock(id) == place;
        if let Some(path) = self.dock.find_tab_from(same_place)
            && let Ok(leaf) = self.dock.leaf_mut(path.node_path())
        {
            leaf.append_tab(panel_id);
            return;
        }
        let main = self.dock.main_surface();
        let first = main.tabs().next().map(|id| panels.dock(id));
        let Some(first) = first else {
            // All panels are closed or in windows of their own.
            self.dock.main_surface_mut().push_to_first_leaf(panel_id);
            return;
        };
        // The fraction is the share of the upper or left part, whichever of them is new.
        let (split, fraction) = match (place, first) {
            (Dock::Bottom, _) => (Split::Below, ABOVE_BOTTOM),
            (Dock::Left, _) => (Split::Left, SIDE),
            (Dock::Right, _) => (Split::Right, 1.0 - SIDE),
            // The main area opens after the others.
            (_, Dock::Left) => (Split::Right, SIDE),
            (_, Dock::Right) => (Split::Left, 1.0 - SIDE),
            _ => (Split::Above, ABOVE_BOTTOM),
        };
        let main = self.dock.main_surface_mut();
        main.split_tabs(NodeIndex::root(), split, fraction, vec![panel_id]);
    }

    /// Moves the keyboard focus to the next panel, then to the window with options and the page in it, to the documentation,
    /// and at last back to the shell and what modules ask. A panel keeps Tab for itself, so this is the way out of it without a mouse.
    fn move_focus(&mut self, ctx: &Context, backwards: bool) {
        let tabs = self.dock.iter_all_tabs().map(|(_, id)| id);
        let tabs = tabs.filter(|id| !self.panels.has_failed(id));
        let mut stops: Vec<Stop> = tabs.map(|id| Stop::Panel(id.clone())).collect();
        if self.options.is_open() {
            stops.push(Stop::Options);
        }
        if let Some(page_id) = self
            .options
            .page()
            .filter(|_| self.options.has_working_page())
        {
            stops.push(Stop::Panel(page_id.to_owned()));
        }
        if self.documentation.is_open() {
            stops.push(Stop::Documentation);
        }
        stops.push(Stop::Shell);
        let current = match self.focused(ctx) {
            Some(panel_id) => Stop::Panel(panel_id),
            None if self.options.has_focus() => Stop::Options,
            None if self.documentation.has_focus() => Stop::Documentation,
            None => Stop::Shell,
        };
        let last = stops.len() - 1;
        let current = stops.iter().position(|stop| *stop == current);
        let step = if backwards { last } else { 1 };
        let next = (current.unwrap_or(last) + step) % stops.len();
        match stops.swap_remove(next) {
            Stop::Panel(panel_id) => self.show_panel(ctx, &panel_id),
            Stop::Options => {
                self.options.open();
                ctx.request_repaint();
            }
            Stop::Documentation => {
                self.documentation.open();
                ctx.request_repaint();
            }
            Stop::Shell => {
                // The oldest question, if there is one.
                let asked = self.asked.iter_mut().min_by_key(|(id, _)| **id);
                if let Some((_, asked)) = asked {
                    asked.request_focus();
                }
                ctx.memory_mut(|memory| {
                    if let Some(id) = memory.focused() {
                        memory.surrender_focus(id);
                    }
                });
            }
        }
    }
}

/// A place that F6 leads to.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// A panel, or the page of a module in the window with options.
    Panel(String),
    /// The rest of the window with options.
    Options,
    Documentation,
    Shell,
}

/// What can be done at the moment, apart from commands of modules.
#[derive(Debug, Default)]
struct Possible {
    /// The standard commands of the panel that the user works in.
    offered: Vec<Standard>,
    /// Whether that panel has a tab.
    in_tab: bool,
    /// The sizes that differ from the one now.
    zoom: Vec<Zoom>,
    /// Whether there is a tab to close.
    can_close: bool,
    /// Whether a module opens files.
    can_open: bool,
    /// Whether files were opened before.
    has_recent: bool,
    /// Whether there may be something to copy. The shell does not know what is selected in a panel, which can also be a
    /// text that can't be changed.
    can_copy: bool,
    /// Whether the cursor is in a text field.
    has_text_field: bool,
}

impl Possible {
    fn can_run(&self, catalogue: &Catalogue, action: &Action) -> bool {
        match action {
            Action::RunCommand(command_id) => catalogue.can_run_command(command_id),
            Action::Standard(standard) => self.offered.contains(standard),
            Action::Minimize => self.in_tab,
            Action::CloseTab => self.can_close,
            Action::OpenFile | Action::OpenRecent(_) => self.can_open,
            Action::ClearRecent => self.has_recent,
            Action::Zoom(zoom) => self.zoom.contains(zoom),
            Action::Text(TextCommand::Copy) => self.can_copy,
            Action::Text(_) => self.has_text_field,
            Action::ShowPanel(_)
            | Action::OpenMenus
            | Action::OpenSelectionMenu
            | Action::FindCommand
            | Action::ShowOptions
            | Action::ShowModules
            | Action::ShowDocumentation
            | Action::UseLayout(_)
            | Action::ManageLayouts
            | Action::ResetLayout
            | Action::FullScreen
            | Action::ShowShortcuts
            | Action::ShowAbout
            | Action::NextPanel
            | Action::PreviousPanel
            | Action::Exit => true,
        }
    }
}

/// How the tabs look.
pub(crate) fn dock_style(ui: &Ui) -> Style {
    let mut style = Style::from_egui(ui.style());
    // Room for the border only. Modules have margins of their own.
    style.tab.tab_body.inner_margin = Margin::same(1);
    // In egui_dock 0.23, the scroll bar of tabs that don't fit can have the same ID in the main window and
    // in a floating one. egui panics then in debug builds. The mouse wheel scrolls the tabs all the same.
    style.tab_bar.show_scroll_bar_on_overflow = false;
    style
}

impl App for Shell {
    /// What shows where nothing is drawn, such as at the rounded corners of tabs. It would be almost black otherwise, also
    /// with light colors.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &Context, frame: &mut Frame) {
        self.main_window.set_monitors(Monitors::of(frame));
        self.follow_file_dialogs(|title, content| file_dialog::open(title, content, ctx, frame));
        self.before_frame(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        self.draw(ui);
    }

    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        self.follow_files(ctx, input, pointer::find);
        #[cfg(target_os = "linux")]
        if let Some(theme) = &mut self.system_theme {
            input.system_theme = input.system_theme.or(theme.get());
        }
    }

    fn on_exit(&mut self, _gl: Option<&Glow>) {
        // While the window that they belong to is still there.
        self.file_dialogs.clear();
        self.files.dialog = None;
        self.save();
        self.panels.catalogue.close();
    }
}

/// The size that the window had when the layout was saved, for a new window. [`Shell::new`] says what is wrong if the
/// layout can't be used.
pub(crate) fn window_size(state: &StateDir) -> WindowSize {
    let read = |file| state.read(file).ok().flatten();
    let layouts = read(LAYOUTS_FILE).and_then(|layouts| Layouts::decode(&layouts).ok());
    let start = layouts.and_then(|layouts| layouts.get(layouts.start()?).cloned());
    let last = || read(LAYOUT_FILE).and_then(|layout| Layout::decode(&layout).ok());
    let layout = start.or_else(last);
    layout.map_or_else(WindowSize::default, |layout| layout.main_window())
}

/// Which modules are used, before there is a shell. [`Shell::new`] says what is wrong if that can't be read.
pub(crate) fn module_choices(state: &StateDir, program: &Program) -> Choices {
    let saved = state.read(MODULES_FILE).ok().flatten();
    let choices = saved.and_then(|choices| ModuleChoices::decode(&choices).ok());
    choices.unwrap_or_default().for_host(&program.off)
}

fn write(state: &StateDir, file: &str, contents: Result<Vec<u8>, String>) -> Result<(), String> {
    let written = state.write(file, &contents?);
    written.map_err(|error| error.to_string())
}

/// Something that was saved. A file that can't be used is moved away, since saving would replace it.
fn read<T>(state: &StateDir, file: &str, decode: impl Fn(&[u8]) -> Result<T, String>) -> Option<T> {
    let result = state.read(file).map_err(|error| error.to_string());
    match result.and_then(|contents| contents.as_deref().map(decode).transpose()) {
        Ok(saved) => saved,
        Err(error) => {
            error!("the saved {file} can't be used: {error}");
            if let Err(error) = state.set_aside(file) {
                error!("the saved {file} can't be moved away: {error}");
            }
            None
        }
    }
}

impl TabViewer for Panels {
    type Tab = String;

    fn id(&mut self, panel_id: &mut String) -> Id {
        Id::unique(("panework tab", panel_id))
    }

    fn title(&mut self, panel_id: &mut String) -> WidgetText {
        self.title_with_mark(panel_id).into()
    }

    /// Only notes it. The shell closes the tab in the next frame, and may have to ask first.
    fn on_close(&mut self, panel_id: &mut String) -> OnCloseResponse {
        // egui_dock can ask twice.
        if !self.to_close.contains(panel_id) {
            self.to_close.push(panel_id.clone());
        }
        OnCloseResponse::Ignore
    }

    /// More items for the menu of a tab. The shell does it after the tabs were drawn.
    fn context_menu(&mut self, ui: &mut Ui, panel_id: &mut String, _path: NodePath) {
        let [_, minimize] = MINIMIZE;
        if ui.button(minimize).clicked() {
            self.to_minimize = Some(panel_id.clone());
            ui.close();
        }
    }

    /// Only called for tabs that can be seen, so a panel in the background loads nothing.
    fn ui(&mut self, ui: &mut Ui, panel_id: &mut String) {
        if panel_id == properties::PANEL {
            self.show_properties(ui);
        } else {
            self.show(ui, panel_id);
        }
    }

    /// Modules scroll their own content.
    fn scroll_bars(&self, _panel_id: &String) -> [bool; 2] {
        [false, false]
    }
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod shell_tests;
