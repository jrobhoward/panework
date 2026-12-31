use egui::{
    Align, Align2, CentralPanel, Context, Frame, Id, Key, Layout, Order, Panel, Popup, ScrollArea,
    Ui, Window, vec2,
};

use crate::appearance;

/// Size of the window when it opens for the first time, in points.
const SIZE: [f32; 2] = [560.0, 360.0];
/// Smallest size of the window, in points.
const MIN_SIZE: [f32; 2] = [360.0, 200.0];
/// Width of the list of pages, in points.
const LIST_WIDTH: f32 = 140.0;
/// How many frames the window tries to get the keyboard focus. egui needs two for a new window.
const FOCUS_FRAMES: u32 = 4;

/// The window with options. Everything else can be used while it is open, so that the user sees what a change does.
#[derive(Debug, Default)]
pub(crate) struct Options {
    is_open: bool,
    /// For how many more frames the list of pages should get the keyboard focus.
    focus_list: u32,
    /// Whether Escape closed the window if it were pressed now. When it is pressed, egui takes the focus away first.
    escape_closes: bool,
}

impl Options {
    /// Opens the window in the next frame, and gives it the keyboard focus.
    pub(crate) fn open(&mut self) {
        self.is_open = true;
        self.focus_list = FOCUS_FRAMES;
    }

    /// Call it in every frame. Returns whether the user has closed the window.
    pub(crate) fn show(&mut self, ctx: &Context) -> bool {
        if !self.is_open {
            return false;
        }
        let escaped = self.escape_closes && ctx.input(|input| input.key_pressed(Key::Escape));
        let mut open = true;
        let window = Window::new("Options")
            .id(Id::unique("modshell options"))
            // Above floating panels.
            .order(Order::Foreground)
            .collapsible(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_size(SIZE)
            .min_size(MIN_SIZE)
            .open(&mut open);
        let window = window.show(ctx, |ui| self.contents(ui));
        self.is_open = open && !escaped;
        let layer = window.map(|window| window.response.layer_id);
        let focused = ctx.memory(|memory| memory.focused());
        let is_here = focused.is_none_or(|id| {
            let focused = ctx.read_response(id);
            focused.map(|focused| focused.layer_id) == layer
        });
        self.escape_closes = is_here && !Popup::is_any_open(ctx);
        !self.is_open
    }

    fn contents(&mut self, ui: &mut Ui) {
        let list = Panel::left("pages").resizable(false).exact_size(LIST_WIDTH);
        list.frame(Frame::NONE).show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| self.list(ui));
            });
        });
        let margin = Frame::NONE.inner_margin(vec2(8.0, 0.0));
        CentralPanel::default()
            .frame(margin)
            .show(ui, |ui| ScrollArea::vertical().show(ui, appearance::show));
    }

    /// The titles of the pages.
    fn list(&mut self, ui: &mut Ui) {
        let page = ui.selectable_label(true, "Appearance");
        self.focus_list = self.focus_list.saturating_sub(1);
        if self.focus_list > 0 && !page.has_focus() {
            page.request_focus();
            ui.ctx().request_repaint();
        }
    }
}
