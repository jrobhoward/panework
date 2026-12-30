use egui::{Align2, Context, Id, Key, Order, RichText, ScrollArea, Ui, Window, vec2};
use modshell_host::{Dialog, DialogChoice};

/// Width of the text, in points.
const WIDTH: f32 = 360.0;
/// How far apart the questions of several modules appear, in points.
const STEP: f32 = 24.0;

/// What the shell knows about a question of a module that it shows.
#[derive(Debug, Default)]
pub(crate) struct Asked {
    /// How often it was shown.
    frames: u32,
    /// Whether the first button should get the keyboard focus.
    wants_focus: bool,
    /// Whether a button had the focus in the last frame.
    had_focus: bool,
    /// The panel that had the focus last, by ID.
    last_focused: Option<String>,
}

impl Asked {
    /// Call it in every frame before [`Asked::show`], with the panel that has the focus. `may_take` says whether
    /// the question may take the focus when it is new.
    pub(crate) fn follow_focus(&mut self, focused: Option<&String>, may_take: bool) {
        if focused.is_some() {
            self.last_focused = focused.cloned();
        }
        // The panel of the command that led to the question gets the focus in the frame after the first one.
        if self.frames == 1 && may_take {
            self.wants_focus = true;
        }
        self.frames = self.frames.saturating_add(1);
    }

    pub(crate) fn request_focus(&mut self) {
        self.wants_focus = true;
    }

    /// The panel to go on with after the question, if the user was busy with that.
    pub(crate) fn return_to(&self) -> Option<String> {
        self.last_focused.clone().filter(|_| self.had_focus)
    }

    /// Shows the question. `place` is its number among all that are shown. Returns what the user did, if anything.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        dialog: &Dialog,
        text: &str,
        buttons: &[String],
        place: usize,
    ) -> Option<DialogChoice> {
        // egui has taken the focus away by now.
        let escaped = self.had_focus && ctx.input(|input| input.key_pressed(Key::Escape));
        #[allow(
            clippy::cast_precision_loss,
            reason = "there are not that many modules"
        )]
        let offset = vec2(STEP, STEP) * place as f32;
        let title = if dialog.title.is_empty() {
            &dialog.module
        } else {
            &dialog.title
        };
        let mut open = true;
        let window = Window::new(title)
            .id(Id::unique(("modshell dialog", dialog.id)))
            // Above floating panels.
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center() + offset)
            .open(&mut open);
        let response = window.show(ctx, |ui| self.contents(ui, dialog, text, buttons));
        let clicked = response.and_then(|response| response.inner).flatten();
        let closed = (escaped || !open).then_some(DialogChoice::Nothing);
        let choice = clicked.map(DialogChoice::Button).or(closed);
        if choice.is_some() {
            // The click or the key has taken the focus away, and the panel should get it back.
            self.had_focus = true;
        } else if self.frames <= 2 {
            // It is laid out in the first frame, and gets the focus in the second one.
            ctx.request_repaint();
        }
        choice
    }

    /// Returns the index of the button that was clicked.
    fn contents(
        &mut self,
        ui: &mut Ui,
        dialog: &Dialog,
        text: &str,
        buttons: &[String],
    ) -> Option<usize> {
        ui.set_width(WIDTH);
        let height = ui.ctx().content_rect().height() / 2.0;
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            ui.label(text);
        });
        ui.add_space(4.0);
        // So that no module can pretend to be another one.
        ui.label(RichText::new(format!("From the module {}", dialog.module)).weak());
        ui.add_space(8.0);
        let mut clicked = None;
        let mut has_focus = false;
        ui.horizontal_wrapped(|ui| {
            for (index, label) in buttons.iter().enumerate() {
                let button = ui.button(label);
                if index == 0 && self.wants_focus {
                    button.request_focus();
                    self.wants_focus = false;
                }
                if button.clicked() {
                    clicked = Some(index);
                }
                has_focus |= button.has_focus();
            }
        });
        self.had_focus = has_focus;
        clicked
    }
}
