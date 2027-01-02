//! The keys of Vim. They know nothing of the screen, only how many lines it has.
//!
//! What is typed in normal mode is collected until it is a command, such as `2dw`. [`command`] reads it, [`motion`] knows
//! where its movement leads, and [`Vim`] changes the text. Everything that one insert mode types is one step to undo.

mod command;
mod motion;

use std::ops::Range;

use panework::egui::{Key, Modifiers};

use self::command::{BACKSPACE, Command, Counted, ENTER, Operator, Place, Stop, parse};
use self::motion::{Extent, Motion, Sign, after, last_line, text_of_line, word_end};
use crate::buffer::Pos;
use crate::columns::{self, Class};
use crate::keys;
use crate::text::{Step, Text};

/// Largest text that is put in at once, in bytes. A number before the command can ask for any size.
const MAX_PUT: usize = 64 << 20;

/// Keys that are shortcuts of the shell, or can be one of another module.
const SHORTCUTS: [&str; 5] = ["Mod+B", "Mod+D", "Mod+F", "Mod+R", "Mod+U"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    Insert,
}

/// The state of the keys in one text.
#[derive(Debug)]
pub(crate) struct Vim {
    mode: Mode,
    /// The start of a command.
    typed: String,
    /// The column to return to after shorter lines.
    column: Option<Column>,
    /// What was looked for last in a line.
    sign: Option<Sign>,
    /// The two ends of the selection as they were left here. If they are others, something else has moved the cursor.
    seen: (Pos, Pos),
}

#[derive(Debug, Clone, Copy)]
enum Column {
    At(usize),
    End,
}

/// The text that was deleted or copied last. All texts share it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Register {
    text: String,
    /// Whether it consists of whole lines. The text ends with a line end then.
    has_lines: bool,
}

/// What a command wants that can't be done in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wish {
    /// A text for the clipboard.
    Copy(String),
}

/// What an operator works on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Span {
    Signs(Range<Pos>),
    /// From the first line to the last one.
    Lines(usize, usize),
}

impl Vim {
    /// Begins in normal mode.
    pub(crate) fn new(text: &mut Text) -> Self {
        let mut vim = Self {
            mode: Mode::Normal,
            typed: String::new(),
            column: None,
            sign: None,
            seen: (Pos::START, Pos::START),
        };
        vim.rest(text);
        vim
    }

    /// What the user should know: the mode, and the start of a command.
    pub(crate) fn status(&self) -> String {
        let mode = match self.mode {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERT",
        };
        if self.typed.is_empty() {
            return mode.to_owned();
        }
        format!("{mode} {}", self.typed)
    }

    /// The shortcuts that are keys of the text now.
    pub(crate) fn shortcuts(&self) -> &'static [&'static str] {
        // On macOS, Vim uses Ctrl too, and the shortcuts have Command.
        if self.mode == Mode::Insert || cfg!(target_os = "macos") {
            return &[];
        }
        &SHORTCUTS
    }

    /// The character that the cursor is on, unless it is between two of them.
    pub(crate) fn block(&self, text: &Text) -> Option<Pos> {
        (self.mode != Mode::Insert).then(|| text.cursor())
    }

    /// Takes note if something else has moved the cursor, such as the mouse or the menu.
    pub(crate) fn follow(&mut self, text: &mut Text) {
        if self.seen == (text.anchor(), text.cursor()) {
            return;
        }
        self.typed.clear();
        self.column = None;
        if text.selection().is_empty() {
            self.rest(text);
        } else {
            self.note(text);
        }
    }

    fn note(&mut self, text: &Text) {
        self.seen = (text.anchor(), text.cursor());
    }

    /// Puts the cursor on a character, if the line has one.
    fn rest(&mut self, text: &mut Text) {
        let Pos { line, byte } = text.cursor();
        let content = text.buffer().line(line);
        if self.mode == Mode::Normal && byte == content.len() {
            let byte = columns::previous(content, byte);
            text.set_cursor(Pos::new(line, byte));
        }
        self.note(text);
    }

    /// Does what typed characters mean.
    pub(crate) fn type_text(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        typed: &str,
    ) -> Option<Wish> {
        if self.mode == Mode::Insert {
            text.type_text(typed);
            self.note(text);
            return None;
        }
        let mut wish = None;
        for sign in typed.chars() {
            if self.mode == Mode::Insert {
                // An input method can bring several at once.
                text.type_text(sign.encode_utf8(&mut [0; 4]));
            } else {
                wish = self.add(text, register, sign).or(wish);
            }
        }
        self.note(text);
        wish
    }

    /// Does what a key means that types no character. `page` is how many lines can be seen.
    pub(crate) fn press(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        key: Key,
        modifiers: Modifiers,
        page: usize,
    ) -> Option<Wish> {
        // Command is for the shortcuts on macOS.
        let has_ctrl = modifiers.ctrl && !modifiers.mac_cmd;
        if key == Key::Escape || has_ctrl && key == Key::OpenBracket {
            self.escape(text);
            return None;
        }
        if self.mode == Mode::Insert {
            self.press_in_insert(text, key, modifiers, page);
            return None;
        }
        if let Some(step) = page_step(key, modifiers, page) {
            self.typed.clear();
            let (lines, is_up) = match step {
                Step::Up(lines) => (lines, true),
                Step::Down(lines) => (lines, false),
                _ => return None,
            };
            if let Some(pos) = self.vertical(text, lines, is_up) {
                text.set_cursor(pos);
            }
            self.rest(text);
            return None;
        }
        if has_ctrl && key == Key::R {
            self.undo(text, true);
            return None;
        }
        let signs = signs(key, modifiers)?;
        // An arrow is never the character that `f` looks for, and nothing that follows `g`.
        if key != Key::Enter && self.typed.ends_with(['f', 'F', 't', 'T', 'r', 'g']) {
            self.typed.clear();
        }
        self.type_text(text, register, signs)
    }

    fn press_in_insert(&mut self, text: &mut Text, key: Key, modifiers: Modifiers, page: usize) {
        let has_ctrl = modifiers.ctrl && !modifiers.mac_cmd;
        match key {
            Key::W if has_ctrl => text.delete(Step::WordLeft),
            Key::U if has_ctrl => text.delete(Step::LineStart),
            _ => {
                if keys::step(key, modifiers, page).is_some() {
                    // What is typed elsewhere is a step of its own.
                    text.group(false);
                    text.group(true);
                }
                keys::press(text, key, modifiers, page);
            }
        }
        self.note(text);
    }

    /// Back to normal mode.
    fn escape(&mut self, text: &mut Text) {
        self.typed.clear();
        if self.mode == Mode::Insert {
            self.leave(text);
            let Pos { line, byte } = text.cursor();
            let byte = columns::previous(text.buffer().line(line), byte);
            text.set_cursor(Pos::new(line, byte));
        } else {
            text.set_cursor(text.cursor());
        }
        self.rest(text);
    }

    /// Ends the insert mode, also if the keys of Vim are turned off.
    pub(crate) fn leave(&mut self, text: &mut Text) {
        self.mode = Mode::Normal;
        text.group(false);
    }

    fn insert(&mut self, text: &mut Text) {
        self.mode = Mode::Insert;
        text.group(true);
    }

    /// Adds a character to the command, and runs it if it is complete.
    fn add(&mut self, text: &mut Text, register: &mut Register, sign: char) -> Option<Wish> {
        self.typed.push(sign);
        let parsed = parse(&self.typed);
        if parsed != Err(Stop::More) {
            self.typed.clear();
        }
        let Counted { count, command } = parsed.ok()?;
        let wish = self.run(text, register, command, count);
        self.rest(text);
        wish
    }

    /// The command is complete.
    fn run(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        command: Command,
        count: Option<usize>,
    ) -> Option<Wish> {
        if let Command::Move(motion) = command {
            self.go(text, motion, count);
            return None;
        }
        // Before the command, since an insert mode can follow.
        let times = count.unwrap_or(1);
        self.column = None;
        match command {
            Command::Operate(operator, way) => {
                let span = self.span(text, operator, way, count)?;
                return self.operate(text, register, operator, &span);
            }
            Command::Insert(place) => self.insert_at(text, place),
            Command::Replace(sign) => replace_signs(text, sign, times),
            Command::SwitchCase => switch_case(text, times),
            Command::Join => join(text, times.max(2) - 1),
            Command::Put { is_before } => put(text, register, times, is_before),
            Command::Undo => {
                for _ in 0..times {
                    if !self.undo(text, false) {
                        break;
                    }
                }
            }
            Command::Move(_) => {}
        }
        None
    }

    /// Returns whether there was something.
    fn undo(&mut self, text: &mut Text, is_redo: bool) -> bool {
        self.typed.clear();
        self.column = None;
        let changed = if is_redo { text.redo() } else { text.undo() };
        if let Some(pos) = changed {
            let last = last_line(text.buffer());
            text.set_cursor(Pos::new(pos.line.min(last), pos.byte));
        }
        self.rest(text);
        changed.is_some()
    }

    fn go(&mut self, text: &mut Text, motion: Motion, count: Option<usize>) {
        let from = text.cursor().line;
        let Some(target) = self.target(text, motion, count) else {
            return;
        };
        let last = last_line(text.buffer()).max(from);
        let target = if target.line > last {
            text.buffer().end_of_line(last)
        } else {
            target
        };
        text.set_cursor(target);
        match motion {
            Motion::Up | Motion::Down => {}
            Motion::LineEnd => self.column = Some(Column::End),
            _ => self.column = None,
        }
    }

    /// Where a movement leads from the cursor.
    fn target(&mut self, text: &Text, motion: Motion, count: Option<usize>) -> Option<Pos> {
        let from = text.cursor();
        match motion {
            Motion::Up => self.vertical(text, count.unwrap_or(1), true),
            Motion::Down => self.vertical(text, count.unwrap_or(1), false),
            Motion::SignAgain { is_back } => {
                let sign = self.sign?;
                let sign = if is_back { sign.reversed() } else { sign };
                let target = Motion::Sign(sign).target(text, from, count);
                if target == Some(from) {
                    // It stops right before the character, so the next one is meant.
                    let count = Some(count.unwrap_or(1).saturating_add(1));
                    return Motion::Sign(sign).target(text, from, count);
                }
                target
            }
            Motion::Sign(sign) => {
                self.sign = Some(sign);
                motion.target(text, from, count)
            }
            _ => motion.target(text, from, count),
        }
    }

    /// Some lines up or down, in the same column. `None` if there is no line.
    fn vertical(&mut self, text: &Text, lines: usize, is_up: bool) -> Option<Pos> {
        let cursor = text.cursor();
        let usual = || Column::At(text.column_of(cursor));
        let column = self.column.unwrap_or_else(usual);
        let last = last_line(text.buffer()).max(cursor.line);
        let line = if is_up {
            cursor.line.saturating_sub(lines)
        } else {
            cursor.line.saturating_add(lines).min(last)
        };
        if line == cursor.line {
            return None;
        }
        self.column = Some(column);
        Some(match column {
            Column::At(column) => text.at_column(line, column),
            Column::End => text.buffer().end_of_line(line),
        })
    }

    /// What an operator works on. `None` if the movement leads nowhere.
    fn span(
        &mut self,
        text: &Text,
        operator: Operator,
        way: Option<Motion>,
        count: Option<usize>,
    ) -> Option<Span> {
        let (buffer, from) = (text.buffer(), text.cursor());
        let times = count.unwrap_or(1);
        let Some(motion) = way else {
            let last = from.line.saturating_add(times - 1);
            return Some(Span::Lines(
                from.line,
                last.min(last_line(buffer).max(from.line)),
            ));
        };
        if let (Operator::Change, Motion::Word { is_big }) = (operator, motion)
            && !at_space(text, from)
        {
            // The spaces after the word stay.
            let mut end = word_end(buffer, from, is_big);
            for _ in 1..times {
                let next = word_end(buffer, after(buffer, end), is_big);
                if next == end {
                    break;
                }
                end = next;
            }
            return Some(Span::Signs(from..behind(text, end)));
        }
        let target = self.target(text, motion, count)?;
        let (start, mut end) = (from.min(target), from.max(target));
        let mut extent = motion.extent();
        if extent == Extent::With {
            end = behind(text, end);
        } else if extent == Extent::Before && end.line > start.line {
            let indentation = columns::indentation(buffer.line(end.line));
            let is_word = matches!(motion, Motion::Word { .. }) && end.byte <= indentation;
            if is_word || end.byte == 0 {
                // The line end stays if nothing of the next line is meant.
                end = buffer.end_of_line(end.line - 1);
                if !is_word && start.byte <= columns::indentation(buffer.line(start.line)) {
                    extent = Extent::Lines;
                }
            }
        }
        if let Operator::Indent | Operator::Unindent = operator {
            extent = Extent::Lines;
        }
        Some(if extent == Extent::Lines {
            Span::Lines(start.line, end.line)
        } else {
            Span::Signs(start..end.max(start))
        })
    }

    fn operate(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        operator: Operator,
        span: &Span,
    ) -> Option<Wish> {
        if let Operator::Indent | Operator::Unindent = operator {
            let (first, last) = span.lines();
            text.shift(first..last + 1, 1, operator == Operator::Unindent);
            return None;
        }
        let content = span.content(text);
        if !content.text.is_empty() {
            *register = content;
        }
        match operator {
            Operator::Yank => {
                let cursor = text.cursor();
                match span {
                    Span::Signs(range) => text.set_cursor(range.start),
                    // In the same column, if it is another line at all.
                    Span::Lines(first, _) => {
                        text.set_cursor(text.at_column(*first, text.column_of(cursor)));
                    }
                }
                return Some(Wish::Copy(register.text.clone()));
            }
            Operator::Change => {
                self.insert(text);
                let range = match span {
                    Span::Signs(range) => range.clone(),
                    Span::Lines(first, last) => {
                        let start = text_of_line(text.buffer(), *first);
                        start..text.buffer().end_of_line(*last)
                    }
                };
                text.set_cursor(range.start);
                text.replace(range, "");
            }
            _ => match span {
                Span::Signs(range) => {
                    text.set_cursor(range.start);
                    text.replace(range.clone(), "");
                }
                Span::Lines(first, last) => delete_lines(text, *first, *last),
            },
        }
        None
    }

    fn insert_at(&mut self, text: &mut Text, place: Place) {
        let cursor = text.cursor();
        let end = text.buffer().end_of_line(cursor.line);
        let pos = match place {
            Place::Here => cursor,
            Place::After => behind(text, cursor),
            Place::LineText => text_of_line(text.buffer(), cursor.line),
            Place::LineEnd | Place::LineBelow => end,
            Place::LineAbove => Pos::new(cursor.line, 0),
        };
        self.insert(text);
        text.set_cursor(pos);
        if place == Place::LineBelow {
            text.new_line();
        } else if place == Place::LineAbove {
            let line = text.buffer().line(cursor.line);
            let indentation = line[..columns::indentation(line)].to_owned();
            text.replace(pos..pos, &format!("{indentation}\n"));
            text.set_cursor(Pos::new(cursor.line, indentation.len()));
        }
    }
}

impl Span {
    fn lines(&self) -> (usize, usize) {
        match self {
            Self::Signs(range) => (range.start.line, range.end.line),
            Self::Lines(first, last) => (*first, *last),
        }
    }

    fn content(&self, text: &Text) -> Register {
        let buffer = text.buffer();
        match self {
            Self::Signs(range) => Register {
                text: buffer.slice(range.clone()),
                has_lines: false,
            },
            Self::Lines(first, last) => {
                let range = Pos::new(*first, 0)..buffer.end_of_line(*last);
                Register {
                    text: format!("{}\n", buffer.slice(range)),
                    has_lines: true,
                }
            }
        }
    }
}

/// How far the keys for pages lead.
pub(crate) fn page_step(key: Key, modifiers: Modifiers, page: usize) -> Option<Step> {
    let has_ctrl = modifiers.ctrl && !modifiers.mac_cmd;
    // One line stays, so that it is clear how the text goes on.
    let whole = page.saturating_sub(1).max(1);
    let half = (page / 2).max(1);
    match key {
        Key::PageUp => Some(Step::Up(whole)),
        Key::PageDown => Some(Step::Down(whole)),
        Key::B if has_ctrl => Some(Step::Up(whole)),
        Key::F if has_ctrl => Some(Step::Down(whole)),
        Key::U if has_ctrl => Some(Step::Up(half)),
        Key::D if has_ctrl => Some(Step::Down(half)),
        _ => None,
    }
}

/// The command for a key that types no character.
fn signs(key: Key, modifiers: Modifiers) -> Option<&'static str> {
    let by_words = modifiers.alt || modifiers.ctrl;
    let signs = match key {
        Key::ArrowLeft if by_words => "b",
        Key::ArrowRight if by_words => "w",
        Key::ArrowLeft => "h",
        Key::ArrowRight => "l",
        Key::ArrowUp => "k",
        Key::ArrowDown => "j",
        Key::Home if modifiers.command => "gg",
        Key::End if modifiers.command => "G",
        Key::Home => "0",
        Key::End => "$",
        Key::Enter => ENTER,
        Key::Backspace => BACKSPACE,
        Key::Delete => "x",
        _ => return None,
    };
    Some(signs)
}

/// The place after a character in the same line.
fn behind(text: &Text, pos: Pos) -> Pos {
    let line = text.buffer().line(pos.line);
    Pos::new(pos.line, columns::next(line, pos.byte))
}

fn at_space(text: &Text, pos: Pos) -> bool {
    let rest = text.buffer().line(pos.line).get(pos.byte..);
    let sign = rest.and_then(|rest| rest.chars().next());
    sign.is_none_or(|sign| Class::of(sign) == Class::Space)
}

fn delete_lines(text: &mut Text, first: usize, last: usize) {
    let buffer = text.buffer();
    let range = if last < buffer.last_line() {
        Pos::new(first, 0)..Pos::new(last + 1, 0)
    } else if first > 0 {
        buffer.end_of_line(first - 1)..buffer.end()
    } else {
        Pos::START..buffer.end()
    };
    text.replace(range, "");
    let line = first.min(last_line(text.buffer()));
    text.set_cursor(text_of_line(text.buffer(), line));
}

/// The places after each of the next characters in the line.
fn next_places(text: &Text, count: usize) -> Vec<Pos> {
    let cursor = text.cursor();
    let end = text.buffer().end_of_line(cursor.line);
    let mut places = Vec::new();
    let mut pos = cursor;
    while pos < end && places.len() < count {
        pos = behind(text, pos);
        places.push(pos);
    }
    places
}

fn replace_signs(text: &mut Text, sign: char, count: usize) {
    let places = next_places(text, count);
    let Some(end) = places.last().filter(|_| places.len() == count) else {
        return;
    };
    let range = text.cursor()..*end;
    if ENTER.starts_with(sign) {
        return text.replace(range, "\n");
    }
    text.replace(range, &sign.to_string().repeat(count));
    let Pos { line, byte } = text.cursor();
    text.set_cursor(Pos::new(line, byte - sign.len_utf8()));
}

fn switch_case(text: &mut Text, count: usize) {
    let Some(end) = next_places(text, count).pop() else {
        return;
    };
    let range = text.cursor()..end;
    let mut switched = String::new();
    for sign in text.buffer().slice(range.clone()).chars() {
        if sign.is_uppercase() {
            switched.extend(sign.to_lowercase());
        } else {
            switched.extend(sign.to_uppercase());
        }
    }
    text.replace(range, &switched);
}

/// Puts some lines at the end of the one with the cursor, with a space between them.
fn join(text: &mut Text, count: usize) {
    text.group(true);
    for _ in 0..count {
        let line = text.cursor().line;
        if line >= last_line(text.buffer()) {
            break;
        }
        let end = text.buffer().end_of_line(line);
        let next = text_of_line(text.buffer(), line + 1);
        let first = &text.buffer().line(line);
        let rest = &text.buffer().line(line + 1)[next.byte..];
        let has_space = first.is_empty() || first.ends_with(char::is_whitespace);
        let space = if has_space || rest.is_empty() || rest.starts_with(')') {
            ""
        } else {
            " "
        };
        text.replace(end..next, space);
        text.set_cursor(end);
    }
    text.group(false);
}

/// Puts in what was deleted or copied, after the cursor or before it.
fn put(text: &mut Text, register: &Register, count: usize, is_before: bool) {
    let length = register.text.len();
    if length == 0 {
        return;
    }
    let content = register.text.repeat(count.min((MAX_PUT / length).max(1)));
    let cursor = text.cursor();
    if !register.has_lines {
        let pos = if is_before {
            cursor
        } else {
            behind(text, cursor)
        };
        text.replace(pos..pos, &content);
        if content.contains('\n') {
            text.set_cursor(pos);
        } else {
            let Pos { line, byte } = text.cursor();
            let last = columns::previous(text.buffer().line(line), byte);
            text.set_cursor(Pos::new(line, last));
        }
        return;
    }
    let line = if is_before {
        cursor.line
    } else {
        cursor.line + 1
    };
    if line > text.buffer().last_line() {
        let end = text.buffer().end();
        let lines = content.strip_suffix('\n').unwrap_or(&content);
        text.replace(end..end, &format!("\n{lines}"));
    } else {
        let start = Pos::new(line, 0);
        text.replace(start..start, &content);
    }
    text.set_cursor(text_of_line(text.buffer(), line));
}

#[cfg(test)]
#[path = "vim_tests.rs"]
mod vim_tests;
