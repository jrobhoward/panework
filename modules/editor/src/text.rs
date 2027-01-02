//! A text with a cursor and a selection, and what the user can do to it. It knows nothing of keys or of the screen.

use std::ops::Range;

use crate::buffer::{Buffer, Pos};
use crate::columns::{self, Class};

/// What a tab is in this text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Indent {
    /// Columns of one level, and of a tab.
    pub(crate) width: usize,
    pub(crate) with_tabs: bool,
}

impl Indent {
    /// What the first indented line of a text does. Otherwise `usual`.
    pub(crate) fn of(buffer: &Buffer, usual: Self) -> Self {
        let lines = buffer.lines().iter();
        let mut indented =
            lines.filter(|line| line.starts_with(['\t', ' ']) && !line.trim().is_empty());
        let with_tabs = indented.next().map(|line| line.starts_with('\t'));
        Self {
            with_tabs: with_tabs.unwrap_or(usual.with_tabs),
            ..usual
        }
    }

    /// The text for one level at a column.
    fn text(self, column: usize) -> String {
        if self.with_tabs {
            return "\t".to_owned();
        }
        let width = self.width.max(1);
        " ".repeat(width - column % width)
    }
}

/// Where the cursor goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up(usize),
    Down(usize),
    /// To the first character after the spaces, or to the very start from there.
    LineStart,
    LineEnd,
    Start,
    End,
}

/// What the last change was. Similar ones are taken back together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    Typed { ends_in_space: bool },
    Deleted,
    Other,
}

#[derive(Debug)]
pub(crate) struct Text {
    buffer: Buffer,
    cursor: Pos,
    /// The other end of the selection. The same as `cursor` if there is none.
    anchor: Pos,
    /// The column to return to after shorter lines.
    column: Option<usize>,
    indent: Indent,
    last: Last,
    /// Whether all changes belong together until further notice.
    is_grouped: bool,
}

impl Text {
    /// `usual` counts if the text does not show what its tabs are.
    pub(crate) fn new(text: &str, usual: Indent) -> Self {
        let buffer = Buffer::new(text);
        Self {
            indent: Indent::of(&buffer, usual),
            buffer,
            cursor: Pos::START,
            anchor: Pos::START,
            column: None,
            last: Last::Other,
            is_grouped: false,
        }
    }

    pub(crate) fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// The first line that has changed since the last call.
    pub(crate) fn take_changed(&mut self) -> Option<usize> {
        self.buffer.take_changed()
    }

    pub(crate) fn set_saved(&mut self) {
        self.buffer.set_saved();
        self.last = Last::Other;
    }

    pub(crate) fn set_unsaved(&mut self) {
        self.buffer.set_unsaved();
    }

    /// Columns of a tab.
    pub(crate) fn tab(&self) -> usize {
        self.indent.width.max(1)
    }

    pub(crate) fn set_indent_width(&mut self, width: usize) {
        self.indent.width = width;
    }

    pub(crate) fn cursor(&self) -> Pos {
        self.cursor
    }

    /// The other end of the selection. The same as the cursor if there is none.
    pub(crate) fn anchor(&self) -> Pos {
        self.anchor
    }

    /// The column of a place on the screen.
    pub(crate) fn column_of(&self, pos: Pos) -> usize {
        columns::column_of(self.buffer.line(pos.line), pos.byte, self.tab())
    }

    /// The character that covers a column of a line.
    pub(crate) fn at_column(&self, line: usize, column: usize) -> Pos {
        let line = line.min(self.buffer.last_line());
        Pos::new(
            line,
            columns::byte_at(self.buffer.line(line), column, self.tab()),
        )
    }

    pub(crate) fn selection(&self) -> Range<Pos> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub(crate) fn selected_text(&self) -> String {
        self.buffer.slice(self.selection())
    }

    pub(crate) fn set_cursor(&mut self, pos: Pos) {
        self.select(pos, pos);
    }

    /// Selects from `anchor` to `cursor`, in either direction.
    pub(crate) fn select(&mut self, anchor: Pos, cursor: Pos) {
        self.anchor = self.buffer.clamp(anchor);
        self.cursor = self.buffer.clamp(cursor);
        self.column = None;
        self.last = Last::Other;
    }

    /// Moves only the end of the selection.
    pub(crate) fn extend_to(&mut self, pos: Pos) {
        self.select(self.anchor, pos);
    }

    pub(crate) fn select_all(&mut self) {
        self.select(Pos::START, self.buffer.end());
    }

    /// The word at a place, or the spaces or signs there.
    pub(crate) fn word_at(&self, pos: Pos) -> Range<Pos> {
        let pos = self.buffer.clamp(pos);
        let line = self.buffer.line(pos.line);
        let (before, after) = line.split_at(pos.byte);
        let here = after.chars().next().or_else(|| before.chars().next_back());
        let Some(class) = here.map(Class::of) else {
            return pos..pos;
        };
        let other = |character| Class::of(character) != class;
        let start = before.trim_end_matches(|c| !other(c)).len();
        let end = pos.byte + after.find(other).unwrap_or(after.len());
        Pos::new(pos.line, start)..Pos::new(pos.line, end)
    }

    /// The whole line with its end.
    pub(crate) fn line_at(&self, line: usize) -> Range<Pos> {
        let end = if line < self.buffer.last_line() {
            Pos::new(line + 1, 0)
        } else {
            self.buffer.end()
        };
        Pos::new(line, 0)..end
    }

    /// Where a step leads from a place.
    fn target(&self, from: Pos, step: Step) -> Pos {
        let Pos { line, byte } = from;
        let text = self.buffer.line(line);
        match step {
            Step::Left if byte == 0 && line > 0 => self.buffer.end_of_line(line - 1),
            Step::Left => Pos::new(line, columns::previous(text, byte)),
            Step::Right if byte == text.len() && line < self.buffer.last_line() => {
                Pos::new(line + 1, 0)
            }
            Step::Right => Pos::new(line, columns::next(text, byte)),
            Step::WordLeft if byte == 0 && line > 0 => self.buffer.end_of_line(line - 1),
            Step::WordLeft => {
                let before = text[..byte].trim_end();
                let class = before.chars().next_back().map(Class::of);
                let start = before.trim_end_matches(|c| Some(Class::of(c)) == class);
                Pos::new(line, start.len())
            }
            Step::WordRight if byte == text.len() && line < self.buffer.last_line() => {
                Pos::new(line + 1, 0)
            }
            Step::WordRight => {
                let after = text[byte..].trim_start();
                let class = after.chars().next().map(Class::of);
                let rest = after.trim_start_matches(|c| Some(Class::of(c)) == class);
                Pos::new(line, text.len() - rest.len())
            }
            Step::Up(0) | Step::Down(0) => from,
            Step::Up(_) if line == 0 => Pos::START,
            Step::Down(_) if line == self.buffer.last_line() => self.buffer.end(),
            Step::Up(lines) => self.at_column(line.saturating_sub(lines), self.wanted_column(from)),
            Step::Down(lines) => {
                self.at_column(line.saturating_add(lines), self.wanted_column(from))
            }
            Step::LineStart => {
                let first = columns::indentation(text);
                Pos::new(line, if byte == first { 0 } else { first })
            }
            Step::LineEnd => self.buffer.end_of_line(line),
            Step::Start => Pos::START,
            Step::End => self.buffer.end(),
        }
    }

    fn wanted_column(&self, from: Pos) -> usize {
        self.column.unwrap_or_else(|| self.column_of(from))
    }

    /// Moves the cursor. `selects` says whether the selection grows with it, as with Shift.
    pub(crate) fn go(&mut self, step: Step, selects: bool) {
        let selection = self.selection();
        if !selects && !selection.is_empty() {
            // The ends of the selection come first.
            match step {
                Step::Left => return self.set_cursor(selection.start),
                Step::Right => return self.set_cursor(selection.end),
                _ => {}
            }
        }
        let column = match step {
            Step::Up(_) | Step::Down(_) => Some(self.wanted_column(self.cursor)),
            _ => None,
        };
        let target = self.target(self.cursor, step);
        let anchor = if selects { self.anchor } else { target };
        self.select(anchor, target);
        self.column = column;
    }

    /// Changes the text, and puts the cursor behind what is new. The change can be taken back alone, unless changes are
    /// grouped.
    pub(crate) fn replace(&mut self, range: Range<Pos>, text: &str) {
        self.change(Last::Other, range, text);
    }

    fn change(&mut self, kind: Last, range: Range<Pos>, text: &str) {
        let goes_on = match (self.last, kind) {
            // Words are taken back one by one.
            (Last::Typed { ends_in_space }, Last::Typed { .. }) => {
                !ends_in_space || text.starts_with(char::is_whitespace)
            }
            (Last::Deleted, Last::Deleted) => true,
            _ => false,
        };
        if !goes_on && !self.is_grouped {
            self.buffer.end_step();
        }
        let end = self.buffer.replace(range, text);
        self.set_cursor(end);
        self.last = kind;
    }

    /// Makes all changes until the next call with `false` one step.
    pub(crate) fn group(&mut self, is_grouped: bool) {
        if is_grouped != self.is_grouped {
            self.buffer.end_step();
        }
        self.is_grouped = is_grouped;
        self.last = Last::Other;
    }

    /// Text from the keyboard, in the place of the selection.
    pub(crate) fn type_text(&mut self, text: &str) {
        let ends_in_space = text.ends_with(char::is_whitespace);
        self.change(Last::Typed { ends_in_space }, self.selection(), text);
    }

    /// Text from elsewhere, in the place of the selection.
    pub(crate) fn insert(&mut self, text: &str) {
        self.replace(self.selection(), text);
    }

    /// Begins a new line that is indented like the one before.
    pub(crate) fn new_line(&mut self) {
        let start = self.selection().start;
        let line = self.buffer.line(start.line);
        let indentation = &line[..columns::indentation(line).min(start.byte)];
        let text = format!("\n{indentation}");
        self.insert(&text);
    }

    /// Deletes the selection, or else what is between the cursor and where the step leads.
    pub(crate) fn delete(&mut self, step: Step) {
        let selection = self.selection();
        if !selection.is_empty() {
            return self.replace(selection, "");
        }
        let target = self.target(self.cursor, step);
        let range = self.cursor.min(target)..self.cursor.max(target);
        if !range.is_empty() {
            self.change(Last::Deleted, range, "");
        }
    }

    /// Deletes the selection, or the character before the cursor. Of spaces that indent a line, as many as a tab has.
    pub(crate) fn backspace(&mut self) {
        let Pos { line, byte } = self.cursor;
        let text = self.buffer.line(line);
        let is_indentation = byte > 0 && text[..byte].bytes().all(|byte| byte == b' ');
        if self.selection().is_empty() && is_indentation && !self.indent.with_tabs {
            let start = Pos::new(line, (byte - 1) / self.tab() * self.tab());
            return self.change(Last::Deleted, start..self.cursor, "");
        }
        self.delete(Step::Left);
    }

    /// Deletes some characters before and after the cursor, all in its line. An input method wants that.
    pub(crate) fn delete_around(&mut self, before: usize, after: usize) {
        let Pos { line, byte } = self.cursor;
        let text = self.buffer.line(line);
        let start = text[..byte].char_indices().rev().take(before).last();
        let end = text[byte..].char_indices().nth(after);
        let start = Pos::new(line, start.map_or(byte, |(start, _)| start));
        let end = Pos::new(line, end.map_or(text.len(), |(end, _)| byte + end));
        // What is before the cursor moves it.
        self.replace(start..end, "");
    }

    /// Indents the selected lines, or puts a tab at the cursor.
    pub(crate) fn indent(&mut self) {
        let Range { start, end } = self.selection();
        if start.line == end.line {
            let text = self.indent.text(self.column_of(start));
            return self.insert(&text);
        }
        self.shift_lines(1, false);
    }

    /// Takes one level of indentation from the selected lines, or from the one with the cursor.
    pub(crate) fn unindent(&mut self) {
        self.shift_lines(1, true);
    }

    fn shift_lines(&mut self, levels: usize, is_back: bool) {
        let Range { start, end } = self.selection();
        // A line in which nothing is selected is left as it is.
        let last = if end.byte == 0 && end.line > start.line {
            end.line - 1
        } else {
            end.line
        };
        let (anchor, cursor) = (self.anchor, self.cursor);
        let before: Vec<usize> = [anchor, cursor]
            .map(|pos| self.buffer.line(pos.line).len())
            .into();
        self.shift(start.line..last + 1, levels, is_back);
        let mut ends = [anchor, cursor];
        for (pos, before) in ends.iter_mut().zip(before) {
            let after = self.buffer.line(pos.line).len();
            // A selection that begins at the start of a line goes on to do so.
            if pos.byte > 0 {
                pos.byte = (pos.byte + after).saturating_sub(before);
            }
        }
        self.select(ends[0], ends[1]);
    }

    /// Moves lines to the right or back by some levels, in one step. The cursor ends at the first one.
    pub(crate) fn shift(&mut self, lines: Range<usize>, levels: usize, is_back: bool) {
        let was_grouped = self.is_grouped;
        if !was_grouped {
            self.group(true);
        }
        let level = self.indent.text(0);
        for line in lines.clone() {
            let text = self.buffer.line(line);
            if is_back {
                let columns = levels * self.tab();
                let spaces = columns::indentation(text);
                let end = columns::byte_at(&text[..spaces], columns, self.tab());
                if end > 0 {
                    self.replace(Pos::new(line, 0)..Pos::new(line, end), "");
                }
            } else if !text.is_empty() {
                let start = Pos::new(line, 0);
                self.replace(start..start, &level.repeat(levels));
            }
        }
        if !was_grouped {
            self.group(false);
        }
        let first = lines.start;
        self.set_cursor(Pos::new(
            first,
            columns::indentation(self.buffer.line(first)),
        ));
    }

    /// Takes back the last step, and puts the cursor behind what is there again. Returns where that begins. `None` if there
    /// is nothing to take back.
    pub(crate) fn undo(&mut self) -> Option<Pos> {
        let Range { start, end } = self.buffer.undo()?;
        self.set_cursor(end);
        Some(start)
    }

    pub(crate) fn redo(&mut self) -> Option<Pos> {
        let Range { start, end } = self.buffer.redo()?;
        self.set_cursor(end);
        Some(start)
    }

    /// Takes over another version of the whole text, which can be taken back. The cursor stays in its line.
    pub(crate) fn reload(&mut self, text: &str) {
        let (cursor, column) = (self.cursor, self.column_of(self.cursor));
        self.replace(Pos::START..self.buffer.end(), text);
        self.set_cursor(self.at_column(cursor.line, column));
        self.set_saved();
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod text_tests;
