//! The line above the text with a field for what to find.

use panework::egui::text::{CCursor, CCursorRange};
use panework::egui::text_edit::TextEditState;
use panework::egui::{Id, Key, KeyboardShortcut, Modifiers, Panel, TextEdit, Ui};

use crate::buffer::Pos;
use crate::search::Search;
use crate::text::Text;

/// What the user looks for in a text.
#[derive(Debug, Default)]
pub(crate) struct Find {
    is_open: bool,
    /// What is in the field.
    wanted: String,
    search: Option<Search>,
    /// Where the cursor was before. While the user types, the search begins there again and again.
    from: Pos,
    wants_focus: bool,
    is_missing: bool,
}

/// What happened in the line, for the text below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    Nothing,
    /// The cursor is somewhere else now.
    Moved,
    /// The line is gone, and the text should take the keyboard.
    Closed,
}

impl Find {
    /// Shows the line. The selection is taken over if it is within a line.
    pub(crate) fn open(&mut self, text: &Text) {
        let selected = text.selected_text();
        if !selected.is_empty() && !selected.contains('\n') {
            self.wanted = selected;
            self.search = Search::new(&self.wanted);
        }
        self.is_open = true;
        self.is_missing = false;
        self.wants_focus = true;
        self.from = text.selection().start;
    }

    /// What is marked in the text.
    pub(crate) fn marked(&self) -> Option<&Search> {
        self.search.as_ref().filter(|_| self.is_open)
    }

    /// Selects the next match, or the one before. Goes on at the other end of the text. Returns whether there is one.
    pub(crate) fn go(&mut self, text: &mut Text, is_back: bool) -> bool {
        let Some(search) = &self.search else {
            return false;
        };
        let selection = text.selection();
        let found = if is_back {
            search.previous(text.buffer(), selection.start)
        } else {
            search.next(text.buffer(), selection.end)
        };
        self.is_missing = found.is_none();
        let Some(found) = found else {
            return false;
        };
        text.select(found.start, found.end);
        true
    }

    /// Takes the keys that also count while the text has the keyboard, and draws the line if it is open.
    pub(crate) fn show(&mut self, ui: &mut Ui, text: &mut Text) -> Found {
        let pressed = |ui: &Ui, modifiers, key| {
            ui.input_mut(|input| input.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
        };
        // With Shift first, since the keys without it count with it too.
        let mut go = None;
        if pressed(ui, Modifiers::SHIFT, Key::F3) {
            go = Some(true);
        } else if pressed(ui, Modifiers::NONE, Key::F3) {
            go = Some(false);
        }
        if !self.is_open {
            let has_moved = go.is_some_and(|is_back| self.go(text, is_back));
            return if has_moved {
                Found::Moved
            } else {
                Found::Nothing
            };
        }
        let id = ui.make_persistent_id("find");
        let mut is_closed = pressed(ui, Modifiers::NONE, Key::Escape);
        if ui.memory(|memory| memory.has_focus(id)) {
            if pressed(ui, Modifiers::SHIFT, Key::Enter) {
                go = Some(true);
            } else if pressed(ui, Modifiers::NONE, Key::Enter) {
                go = Some(false);
            }
        }
        let mut has_changed = false;
        Panel::top("find").show(ui, |ui| {
            ui.horizontal(|ui| {
                let field = TextEdit::singleline(&mut self.wanted)
                    .id(id)
                    .return_key(None)
                    .hint_text("Find")
                    .desired_width(200.0);
                let output = field.show(ui);
                if self.wants_focus {
                    self.wants_focus = false;
                    output.response.request_focus();
                    select_all(ui, output.state, &self.wanted, id);
                }
                has_changed = output.response.changed();
                let can_go = !self.wanted.is_empty();
                ui.add_enabled_ui(can_go, |ui| {
                    if ui.button("Previous").clicked() {
                        go = Some(true);
                    }
                    if ui.button("Next").clicked() {
                        go = Some(false);
                    }
                });
                is_closed |= ui.button("Close").clicked();
                if self.is_missing && can_go {
                    ui.label("Not found");
                }
            });
        });
        if is_closed {
            self.is_open = false;
            return Found::Closed;
        }
        if has_changed {
            self.search = Search::new(&self.wanted);
            text.set_cursor(self.from);
            if !self.go(text, false) {
                self.is_missing = self.search.is_some();
            }
            ui.ctx().request_repaint();
            return Found::Moved;
        }
        match go {
            Some(is_back) => {
                // Says so if nothing is found.
                ui.ctx().request_repaint();
                if self.go(text, is_back) {
                    self.from = text.selection().start;
                    Found::Moved
                } else {
                    Found::Nothing
                }
            }
            None => Found::Nothing,
        }
    }
}

/// So that typing replaces what was wanted before.
fn select_all(ui: &Ui, mut state: TextEditState, text: &str, id: Id) {
    let end = CCursor::new(text.chars().count());
    let all = CCursorRange::two(CCursor::new(0), end);
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), id);
}
