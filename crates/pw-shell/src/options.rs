use std::collections::HashMap;
use std::fmt;

use egui::{
    Align, Align2, CentralPanel, Context, Frame, Id, Key, Layout, Order, Popup, ScrollArea, Ui,
    Window, vec2,
};
use pw_host::{Catalogue, HostError, Panel};
use pw_manifest::SettingsPage;

use crate::appearance;
use crate::modules::ModulesPage;
use crate::shortcuts::Shortcuts;

/// Size of the window when it opens for the first time, in points.
const SIZE: [f32; 2] = [560.0, 360.0];
/// Smallest size of the window, in points.
const MIN_SIZE: [f32; 2] = [360.0, 200.0];
/// Width of the list of pages, in points, and its largest share of the window.
const LIST_WIDTH: (f32, f32) = (140.0, 0.4);
/// How many frames the window tries to get the keyboard focus. egui needs two for a new window.
const FOCUS_FRAMES: u32 = 4;

/// The window with options: a page of the shell, and those of modules. Everything else can be used while it is open, so
/// that the user sees what a change does.
#[derive(Default)]
pub(crate) struct Options {
    is_open: bool,
    page: Page,
    /// The list of modules, which is one of the shell's own pages.
    pub(crate) modules: ModulesPage,
    /// The pages of modules that were shown so far. They stay for the same reason as closed panels.
    created: HashMap<String, Result<Panel, HostError>>,
    /// What should get the keyboard focus, and for how many more frames to try.
    focus: Option<(Target, u32)>,
    /// Whether something that the shell itself draws in the window had the focus in the last frame.
    has_focus: bool,
    /// Whether Escape closed the window if it were pressed now. When it is pressed, egui takes the focus away first.
    escape_closes: bool,
}

/// A page in the window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Appearance,
    Modules,
    /// One that a module brings, by its ID.
    Contributed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The title of the page that is shown.
    List,
    /// The page of a module.
    Page,
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("is_open", &self.is_open)
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

/// The settings pages of all modules.
pub(crate) fn pages(catalogue: &Catalogue) -> impl Iterator<Item = &SettingsPage> {
    let manifests = catalogue.manifests();
    manifests.flat_map(|manifest| &manifest.contributes.settings)
}

impl Options {
    pub(crate) fn new(modules: ModulesPage) -> Self {
        Self {
            modules,
            ..Self::default()
        }
    }

    /// Opens the window in the next frame, and gives it the keyboard focus.
    pub(crate) fn open(&mut self) {
        self.is_open = true;
        self.focus = Some((Target::List, FOCUS_FRAMES));
    }

    /// The same, with the list of modules.
    pub(crate) fn open_modules(&mut self) {
        self.page = Page::Modules;
        self.open();
    }

    /// Opens the window at the page of a module in the next frame, and gives that the keyboard focus.
    pub(crate) fn open_page(&mut self, page_id: &str) {
        self.is_open = true;
        self.page = Page::Contributed(page_id.to_owned());
        self.focus = Some((Target::Page, FOCUS_FRAMES));
    }

    #[cfg(test)]
    pub(crate) fn close(&mut self) {
        self.is_open = false;
    }

    /// The pages of modules that were shown so far, by ID.
    pub(crate) fn created(&self) -> &HashMap<String, Result<Panel, HostError>> {
        &self.created
    }

    /// The same, for changes.
    pub(crate) fn created_mut(&mut self) -> &mut HashMap<String, Result<Panel, HostError>> {
        &mut self.created
    }

    pub(crate) fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether something in the window had the keyboard focus in the last frame. The page of a module does not count.
    pub(crate) fn has_focus(&self) -> bool {
        self.is_open && self.has_focus
    }

    /// The ID of the page that is shown, if it is one of a module.
    pub(crate) fn page(&self) -> Option<&str> {
        match &self.page {
            Page::Contributed(page_id) if self.is_open => Some(page_id),
            _ => None,
        }
    }

    /// Whether the page that is shown belongs to a module, and works.
    pub(crate) fn has_working_page(&self) -> bool {
        self.panel().is_some_and(|panel| panel.error().is_none())
    }

    /// Whether the page of a module has the keyboard focus.
    pub(crate) fn is_page_focused(&self, ctx: &Context) -> bool {
        self.panel().is_some_and(|panel| panel.has_focus(ctx))
    }

    fn panel(&self) -> Option<&Panel> {
        self.created.get(self.page()?)?.as_ref().ok()
    }

    /// Call it in every frame. Returns whether the user has closed the window.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        catalogue: &Catalogue,
        shortcuts: &Shortcuts,
    ) -> bool {
        if !self.is_open {
            return false;
        }
        let escaped = self.escape_closes && ctx.input(|input| input.key_pressed(Key::Escape));
        let mut open = true;
        let window = Window::new("Options")
            .id(Id::unique("panework options"))
            // Above floating panels.
            .order(Order::Foreground)
            .collapsible(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_size(SIZE)
            .min_size(MIN_SIZE)
            .open(&mut open);
        let window = window.show(ctx, |ui| self.contents(ui, catalogue, shortcuts));
        if let Some((_, frames)) = &mut self.focus {
            *frames = frames.saturating_sub(1);
            if *frames == 0 {
                self.focus = None;
            }
            ctx.request_repaint();
        }
        let layer = window.map(|window| window.response.layer_id);
        let focused = ctx.memory(|memory| memory.focused());
        let is_here = focused.is_some_and(|id| {
            let focused = ctx.read_response(id);
            focused.map(|focused| focused.layer_id) == layer
        });
        // The module gets all keys of its page, also Escape.
        self.has_focus = is_here && !self.is_page_focused(ctx);
        self.escape_closes = (self.has_focus || focused.is_none()) && !Popup::is_any_open(ctx);
        self.is_open = open && !escaped;
        !self.is_open
    }

    fn contents(&mut self, ui: &mut Ui, catalogue: &Catalogue, shortcuts: &Shortcuts) {
        // The window can be small if everything in it is large.
        let (width, share) = LIST_WIDTH;
        let width = width.min(ui.available_width() * share);
        let list = egui::Panel::left("pages").resizable(false);
        let list = list.exact_size(width).frame(Frame::NONE);
        list.show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    self.entry(ui, &Page::Appearance, "Appearance");
                    self.entry(ui, &Page::Modules, "Modules");
                    for page in pages(catalogue) {
                        let (id, title) = (page.id.clone(), &page.title);
                        ui.push_id(&page.id, |ui| {
                            self.entry(ui, &Page::Contributed(id), title);
                        });
                    }
                });
            });
        });
        let Page::Contributed(page_id) = self.page.clone() else {
            let margin = Frame::NONE.inner_margin(vec2(8.0, 0.0));
            CentralPanel::default().frame(margin).show(ui, |ui| {
                let is_list = self.page == Page::Modules;
                // Each has its own position, and uses the whole width.
                let area = ScrollArea::vertical().id_salt(is_list).auto_shrink(false);
                area.show(ui, |ui| {
                    if is_list {
                        self.modules.show(ui, catalogue, shortcuts);
                    } else {
                        appearance::show(ui);
                    }
                });
            });
            return;
        };
        // Modules have margins of their own.
        CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            let create = || catalogue.create_page(&page_id);
            match self.created.entry(page_id.clone()).or_insert_with(create) {
                Ok(panel) => {
                    if self.focus.is_some_and(|(target, _)| target == Target::Page) {
                        if panel.has_focus(ui.ctx()) {
                            self.focus = None;
                        } else {
                            panel.request_focus(ui.ctx());
                        }
                    }
                    panel.show(ui);
                }
                Err(error) => {
                    ui.label(error.to_string());
                }
            }
        });
    }

    /// The title of a page in the list.
    fn entry(&mut self, ui: &mut Ui, page: &Page, title: &str) {
        let is_shown = self.page == *page;
        let entry = ui.selectable_label(is_shown, title);
        if entry.clicked() {
            self.page = page.clone();
            // The page was perhaps drawn already.
            ui.ctx().request_repaint();
        }
        if is_shown && self.focus.is_some_and(|(target, _)| target == Target::List) {
            if entry.has_focus() {
                self.focus = None;
            } else {
                entry.request_focus();
            }
        }
    }
}
