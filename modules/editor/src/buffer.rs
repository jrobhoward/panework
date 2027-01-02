//! The text, in lines, and the way back to how it was.

use std::mem;
use std::ops::Range;

/// A place between two characters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pos {
    pub(crate) line: usize,
    /// Within the line. Always at the start of a character, or at the end of the line.
    pub(crate) byte: usize,
}

impl Pos {
    pub(crate) const START: Self = Self::new(0, 0);

    pub(crate) const fn new(line: usize, byte: usize) -> Self {
        Self { line, byte }
    }
}

/// A text. Changes are kept in steps, so that they can be taken back.
#[derive(Debug)]
pub(crate) struct Buffer {
    /// Without the line ends. There is always at least one.
    lines: Vec<String>,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// Whether the next change belongs to the last step.
    is_open: bool,
    /// How many steps were done when the text was saved. `None` if there is no way back to that.
    saved: Option<usize>,
    version: u64,
    /// The first line that has changed since [`Buffer::take_changed`].
    changed: Option<usize>,
}

/// Changes that are taken back together.
type Step = Vec<Change>;

#[derive(Debug)]
struct Change {
    start: Pos,
    removed: String,
    inserted: String,
}

impl Buffer {
    pub(crate) fn new(text: &str) -> Self {
        Self {
            lines: text.split('\n').map(str::to_owned).collect(),
            done: Vec::new(),
            undone: Vec::new(),
            is_open: false,
            saved: Some(0),
            version: 0,
            changed: Some(0),
        }
    }

    pub(crate) fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// An empty text for a line that does not exist.
    pub(crate) fn line(&self, line: usize) -> &str {
        self.lines.get(line).map_or("", String::as_str)
    }

    pub(crate) fn lines(&self) -> &[String] {
        &self.lines
    }

    pub(crate) fn last_line(&self) -> usize {
        self.lines.len().saturating_sub(1)
    }

    pub(crate) fn end_of_line(&self, line: usize) -> Pos {
        Pos::new(line, self.line(line).len())
    }

    pub(crate) fn end(&self) -> Pos {
        self.end_of_line(self.last_line())
    }

    /// The closest place before `pos` that exists.
    pub(crate) fn clamp(&self, pos: Pos) -> Pos {
        if pos.line > self.last_line() {
            return self.end();
        }
        let byte = self.line(pos.line).floor_char_boundary(pos.byte);
        Pos::new(pos.line, byte)
    }

    /// Has another value after each change.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The first line that has changed since the last call.
    pub(crate) fn take_changed(&mut self) -> Option<usize> {
        self.changed.take()
    }

    pub(crate) fn slice(&self, range: Range<Pos>) -> String {
        let Range { start, end } = range;
        if start.line == end.line {
            let line = self.line(start.line).get(start.byte..end.byte);
            return line.unwrap_or_default().to_owned();
        }
        let first = self.line(start.line).get(start.byte..).unwrap_or_default();
        let mut text = first.to_owned();
        for line in start.line + 1..end.line {
            text.push('\n');
            text.push_str(self.line(line));
        }
        text.push('\n');
        text.push_str(self.line(end.line).get(..end.byte).unwrap_or_default());
        text
    }

    /// Puts `text` in the place of what is in `range`, and returns the end of it.
    pub(crate) fn replace(&mut self, range: Range<Pos>, text: &str) -> Pos {
        let (start, end) = (self.clamp(range.start), self.clamp(range.end));
        let range = start..end.max(start);
        if range.is_empty() && text.is_empty() {
            return start;
        }
        let removed = self.slice(range.clone());
        let end = self.splice(range, text);
        // The text that was saved is on a way that can't be gone any more.
        if self.saved.is_some_and(|saved| saved > self.done.len()) {
            self.saved = None;
        }
        self.undone.clear();
        let change = Change {
            start,
            removed,
            inserted: text.to_owned(),
        };
        match self.done.last_mut() {
            Some(step) if self.is_open => step.push(change),
            _ => self.done.push(vec![change]),
        }
        self.is_open = true;
        end
    }

    /// Ends the step: the next change can be taken back alone.
    pub(crate) fn end_step(&mut self) {
        self.is_open = false;
    }

    /// Takes back the last step, and returns the text that is there again. It is empty if something was only added.
    pub(crate) fn undo(&mut self) -> Option<Range<Pos>> {
        self.is_open = false;
        let step = self.done.pop()?;
        let mut range = Pos::START..Pos::START;
        for change in step.iter().rev() {
            let end = end_of(change.start, &change.inserted);
            range = change.start..self.splice(change.start..end, &change.removed);
        }
        self.undone.push(step);
        Some(range)
    }

    /// Does again what was taken back last. Returns the place from the first change to the end of the last one.
    pub(crate) fn redo(&mut self) -> Option<Range<Pos>> {
        self.is_open = false;
        let step = self.undone.pop()?;
        let start = step.iter().map(|change| change.start).min()?;
        let mut last = start;
        for change in &step {
            let end = end_of(change.start, &change.removed);
            last = self.splice(change.start..end, &change.inserted);
        }
        self.done.push(step);
        Some(start..last)
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Notes that the text is saved as it is now.
    pub(crate) fn set_saved(&mut self) {
        // Otherwise, a change that follows would count as saved.
        self.is_open = false;
        self.saved = Some(self.done.len());
    }

    /// Notes that what was saved is another text now.
    pub(crate) fn set_unsaved(&mut self) {
        self.saved = None;
    }

    pub(crate) fn is_modified(&self) -> bool {
        self.saved != Some(self.done.len())
    }

    /// Changes the lines. Both ends of the range have to exist. Returns the end of `text`.
    fn splice(&mut self, range: Range<Pos>, text: &str) -> Pos {
        let Range { start, end } = range;
        self.version += 1;
        self.changed = Some(self.changed.map_or(start.line, |line| line.min(start.line)));
        if start.line == end.line && !text.contains('\n') {
            if let Some(line) = self.lines.get_mut(start.line) {
                line.replace_range(start.byte..end.byte, text);
            }
            return Pos::new(start.line, start.byte + text.len());
        }
        let mut new: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let rest = self.line(end.line)[end.byte..].to_owned();
        if let Some(first) = new.first_mut() {
            first.insert_str(0, &self.line(start.line)[..start.byte]);
        }
        let last = start.line + new.len() - 1;
        let mut end_byte = 0;
        if let Some(line) = new.last_mut() {
            end_byte = line.len();
            line.push_str(&rest);
        }
        let old = self.lines.splice(start.line..=end.line, new);
        mem::drop(old);
        Pos::new(last, end_byte)
    }
}

/// Where a text ends that begins at `start`.
fn end_of(start: Pos, text: &str) -> Pos {
    match text.rsplit_once('\n') {
        None => Pos::new(start.line, start.byte + text.len()),
        Some((before, last)) => {
            let lines = before.matches('\n').count() + 1;
            Pos::new(start.line + lines, last.len())
        }
    }
}

#[cfg(test)]
#[path = "buffer_tests.rs"]
mod buffer_tests;
