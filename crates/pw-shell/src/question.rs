use egui::{Context, Id, Modal, RichText, Ui};

/// Width of the text, in points.
const WIDTH: f32 = 360.0;
/// Most panels that are listed by name.
const MAX_LISTED: usize = 10;

/// What closes if the user agrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Closing {
    /// The tabs of these panels, by ID.
    Tabs(Vec<String>),
    Shell,
}

/// What the user decided about changes that are not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Save,
    Discard,
    Cancel,
}

/// Asks whether to save changes before something closes. Nothing below it can be used meanwhile.
#[derive(Debug)]
pub(crate) struct Question {
    pub(crate) closing: Closing,
    /// The panels with changes when the question came up, by ID.
    pub(crate) panels: Vec<String>,
    /// The panel to go on with if the user cancels, by ID.
    pub(crate) return_to: Option<String>,
    /// Why the changes are not saved yet, after the user wanted that.
    pub(crate) problem: Option<String>,
    /// Whether it was shown before.
    shown: bool,
}

impl Question {
    pub(crate) fn new(closing: Closing, panels: Vec<String>, return_to: Option<String>) -> Self {
        Self {
            closing,
            panels,
            return_to,
            problem: None,
            shown: false,
        }
    }

    /// Call it in every frame. `modified` are the titles of the panels with changes.
    pub(crate) fn show(&mut self, ctx: &Context, modified: &[String]) -> Option<Answer> {
        let modal = Modal::new(Id::unique("panework question"));
        let response = modal.show(ctx, |ui| {
            ui.set_width(WIDTH);
            self.contents(ui, modified)
        });
        self.shown = true;
        // Escape, or a click beside it.
        let cancelled = response.should_close().then_some(Answer::Cancel);
        response.inner.or(cancelled)
    }

    fn contents(&self, ui: &mut Ui, modified: &[String]) -> Option<Answer> {
        ui.label(RichText::new("Save the changes?").heading());
        let reason = match self.closing {
            Closing::Tabs(_) => "They are lost if the tab closes without saving.",
            Closing::Shell => "They are lost if the program closes without saving.",
        };
        ui.label(reason);
        ui.add_space(4.0);
        for title in modified.iter().take(MAX_LISTED) {
            ui.label(format!("• {title}"));
        }
        if let Some(more) = modified
            .len()
            .checked_sub(MAX_LISTED)
            .filter(|more| *more > 0)
        {
            ui.label(format!("and {more} more"));
        }
        if let Some(problem) = &self.problem {
            ui.add_space(4.0);
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.add_space(8.0);
        let several = modified.len() > 1;
        let (save, discard) = if several {
            ("Save all", "Discard all")
        } else {
            ("Save", "Discard")
        };
        let mut answer = None;
        ui.horizontal(|ui| {
            let save = ui.button(save);
            if !self.shown {
                // Also takes the keyboard from the panel below.
                save.request_focus();
            }
            for (button, meaning) in [
                (save, Answer::Save),
                (ui.button(discard), Answer::Discard),
                (ui.button("Cancel"), Answer::Cancel),
            ] {
                if button.clicked() {
                    answer = Some(meaning);
                }
            }
        });
        answer
    }
}
