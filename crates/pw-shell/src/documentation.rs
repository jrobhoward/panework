use std::collections::HashMap;

use egui::style::ScrollAnimation;
use egui::{
    Align, Align2, CentralPanel, Context, Frame, Id, Key, Layout, Order, OutputCommand, ScrollArea,
    Ui, Window, vec2,
};
use pw_host::{Catalogue, is_web_address};

/// Size of the window when it opens for the first time, in points.
const SIZE: [f32; 2] = [680.0, 440.0];
/// Smallest size of the window, in points.
const MIN_SIZE: [f32; 2] = [360.0, 200.0];
/// Width of the list of texts, in points, and its largest share of the window.
const LIST_WIDTH: (f32, f32) = (150.0, 0.4);
/// How far Page up and Page down move the text, as a share of its height.
const STEP: f32 = 0.9;
/// How many frames the window tries to get the keyboard focus. egui needs two for a new window.
const FOCUS_FRAMES: u32 = 4;
/// What the shell itself explains.
const OWN: (&str, &str) = ("The window", include_str!("help.md"));

/// The window with texts for the user: one of the shell, and those that modules bring. Everything else can be used while
/// it is open, so that the user can try what they read. No module is loaded for it.
#[derive(Debug, Default)]
pub(crate) struct Documentation {
    is_open: bool,
    /// The text that is shown. `None` stands for the shell's own.
    shown: Option<Text>,
    /// The texts of modules that were shown so far, or why they can't be read.
    read: HashMap<Text, Result<String, String>>,
    /// For how many more frames to try to give the title of the text in the list the keyboard focus.
    focus: u32,
    /// Whether something in the window had the focus in the last frame.
    has_focus: bool,
    /// Whether Escape closed the window if it were pressed now. When it is pressed, egui takes the focus away first.
    escape_closes: bool,
}

/// Where the text of a module is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Text {
    module: String,
    file: String,
}

impl Documentation {
    /// Opens the window in the next frame, and gives it the keyboard focus.
    pub(crate) fn open(&mut self) {
        self.is_open = true;
        self.focus = FOCUS_FRAMES;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether something in the window had the keyboard focus in the last frame.
    pub(crate) fn has_focus(&self) -> bool {
        self.is_open && self.has_focus
    }

    /// Call it in every frame. Returns whether the user has closed the window.
    pub(crate) fn show(&mut self, ctx: &Context, catalogue: &Catalogue) -> bool {
        if !self.is_open {
            return false;
        }
        let escaped = self.escape_closes && ctx.input(|input| input.key_pressed(Key::Escape));
        let mut open = true;
        let window = Window::new("Documentation")
            .id(Id::unique("panework documentation"))
            // Above floating panels.
            .order(Order::Foreground)
            .collapsible(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_size(SIZE)
            .min_size(MIN_SIZE)
            .open(&mut open);
        let window = window.show(ctx, |ui| self.contents(ui, catalogue));
        if self.focus > 0 {
            self.focus -= 1;
            ctx.request_repaint();
        }
        // The system may open other addresses with any program.
        ctx.output_mut(|output| {
            output.commands.retain(|command| {
                !matches!(command, OutputCommand::OpenUrl(link) if !is_web_address(&link.url))
            });
        });
        let layer = window.map(|window| window.response.layer_id);
        let focused = ctx.memory(|memory| memory.focused());
        self.has_focus = focused.is_some_and(|id| {
            let focused = ctx.read_response(id);
            focused.map(|focused| focused.layer_id) == layer
        });
        self.escape_closes = self.has_focus;
        // After a click into the text, nothing has the keyboard. The list gets it, so that Page down and Escape work.
        let released = ctx.input(|input| {
            let pointer = &input.pointer;
            pointer.any_released().then(|| pointer.interact_pos())
        });
        let clicked = released.flatten().and_then(|pos| ctx.layer_id_at(pos));
        if focused.is_none() && clicked.is_some() && clicked == layer {
            self.focus = FOCUS_FRAMES;
            ctx.request_repaint();
        }
        self.is_open = open && !escaped;
        !self.is_open
    }

    fn contents(&mut self, ui: &mut Ui, catalogue: &Catalogue) {
        // The window can be small if everything in it is large.
        let (width, share) = LIST_WIDTH;
        let width = width.min(ui.available_width() * share);
        let list = egui::Panel::left("texts").resizable(false);
        let list = list.exact_size(width).frame(Frame::NONE);
        list.show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    self.entry(ui, None, OWN.0);
                    for manifest in catalogue.manifests() {
                        for document in &manifest.contributes.docs {
                            let text = Text {
                                module: manifest.id.clone(),
                                file: document.file.clone(),
                            };
                            ui.push_id((&manifest.id, &document.file), |ui| {
                                self.entry(ui, Some(&text), &document.title);
                            });
                        }
                    }
                });
            });
        });
        let margin = Frame::NONE.inner_margin(vec2(8.0, 0.0));
        CentralPanel::default().frame(margin).show(ui, |ui| {
            let moved = self.moved(ui);
            // Each text has its own position.
            let area = ScrollArea::vertical().id_salt(&self.shown);
            area.auto_shrink(false).show(ui, |ui| {
                // An animation would lose a key that is pressed again before its end.
                let at_once = ScrollAnimation::none();
                ui.scroll_with_delta_animation(vec2(0.0, moved), at_once);
                let Some(text) = &self.shown else {
                    pw_markdown::show(ui, OWN.1);
                    return;
                };
                let read = self.read.entry(text.clone()).or_insert_with(|| {
                    let read = catalogue.document(&text.module, &text.file);
                    read.map_err(|error| error.to_string())
                });
                match read {
                    Ok(text) => pw_markdown::show(ui, text),
                    Err(error) => {
                        ui.label(&*error);
                    }
                }
            });
        });
    }

    /// How far the keyboard moves the text. The arrow keys move in the list.
    fn moved(&self, ui: &Ui) -> f32 {
        if !self.has_focus {
            return 0.0;
        }
        let step = ui.available_height() * STEP;
        ui.input(|input| {
            let moved = |key, points| if input.key_pressed(key) { points } else { 0.0 };
            moved(Key::PageUp, step) + moved(Key::PageDown, -step)
        })
    }

    /// The title of a text in the list.
    fn entry(&mut self, ui: &mut Ui, text: Option<&Text>, title: &str) {
        let is_shown = self.shown.as_ref() == text;
        let entry = ui.selectable_label(is_shown, title);
        if entry.clicked() {
            self.shown = text.cloned();
            // The text was perhaps drawn already.
            ui.ctx().request_repaint();
        }
        if is_shown && self.focus > 0 {
            if entry.has_focus() {
                self.focus = 0;
            } else {
                entry.request_focus();
            }
        }
    }
}
