//! The keys of Vim. They know nothing of the screen, only how many lines it has.
//!
//! What is typed in normal mode is collected until it is a command, such as `2dw`. [`command`] reads it, [`motion`] knows
//! where its movement leads, [`object`] finds parts such as words, and [`Vim`] changes the text. Everything that one insert
//! mode types is one step to undo.

mod command;
mod line;
mod motion;
mod object;

use std::mem;
use std::ops::Range;

use panework::egui::{Key, Modifiers};
use unicode_segmentation::UnicodeSegmentation as _;

use self::command::{
    BACKSPACE, Case, Command, Counted, ENTER, Operator, Part, Place, Question, Stop, parse,
    parse_visual,
};
use self::line::LineCommand;
use self::motion::{Extent, Motion, Sign, after, before, last_line, text_of_line, word_end};
use self::object::Object;
use crate::buffer::Pos;
use crate::columns::{self, Class};
use crate::keys;
use crate::search::Search;
use crate::text::{Step, Text};

/// Largest text that is put in at once, in bytes. A number before the command can ask for any size.
const MAX_PUT: usize = 64 << 20;
/// How often something is typed again at most, for the same reason.
const MAX_REPEATED: usize = 1_000;

/// Keys that are shortcuts of the shell, or can be one of another module.
const SHORTCUTS: [&str; 5] = ["Mod+B", "Mod+D", "Mod+F", "Mod+R", "Mod+U"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    Insert,
    Visual(Visual),
}

/// What is selected in visual mode. The characters at both ends belong to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Visual {
    anchor: Pos,
    /// Where the cursor is. That of the text is behind the selection.
    head: Pos,
    /// Whether whole lines are selected.
    has_lines: bool,
}

/// Something that was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Input {
    /// Only a single character, except in insert mode.
    Text(String),
    Key(Key, Modifiers),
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
    /// Everything that was typed since the last command began.
    recorded: Vec<Input>,
    /// Whether nothing else had a part in it since then, such as the mouse.
    is_complete: bool,
    /// The version of the text before it.
    version: u64,
    /// Whether the command leaves [`Vim::change`] as it is, whatever it does to the text.
    keeps_change: bool,
    /// What to do again with `.`: the last command that changed the text.
    change: Vec<Input>,
    /// What to type again when the insert mode ends, as for `3ix`.
    again: Option<Again>,
    /// The line that is typed after `/`, `?` or `:`.
    prompt: Option<Prompt>,
    /// What was looked for last, and whether the search goes back.
    search: Option<(Search, bool)>,
    /// What went wrong, until the next key.
    message: Option<String>,
    /// The two ends of the selection as they were left here. If they are others, something else has moved the cursor.
    seen: (Pos, Pos),
}

#[derive(Debug, Clone)]
struct Prompt {
    question: Question,
    line: String,
    /// Where the cursor was before.
    from: Pos,
    /// What is looked for as long as the line is not finished.
    search: Option<Search>,
}

#[derive(Debug, Clone, Copy)]
struct Again {
    times: usize,
    place: Place,
    /// Where it begins in what was recorded.
    start: usize,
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
    Save,
    Close,
    SaveAndClose,
    /// To close the tab although there are changes.
    Discard,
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
            recorded: Vec::new(),
            is_complete: true,
            version: text.buffer().version(),
            keeps_change: false,
            change: Vec::new(),
            again: None,
            prompt: None,
            search: None,
            message: None,
            seen: (Pos::START, Pos::START),
        };
        vim.rest(text);
        vim
    }

    /// What the user should know: the mode and the start of a command, or a line that is typed.
    pub(crate) fn status(&self) -> String {
        if let Some(Prompt { question, line, .. }) = &self.prompt {
            let sign = match question {
                Question::Search { is_back: false } => '/',
                Question::Search { is_back: true } => '?',
                Question::Command => ':',
            };
            return format!("{sign}{line}");
        }
        if let Some(message) = &self.message {
            return message.clone();
        }
        let mode = match self.mode {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERT",
            Mode::Visual(visual) if visual.has_lines => "VISUAL LINE",
            Mode::Visual(_) => "VISUAL",
        };
        if self.typed.is_empty() {
            return mode.to_owned();
        }
        format!("{mode} {}", self.typed)
    }

    /// What to mark in the text while the user types what to look for.
    pub(crate) fn marked(&self) -> Option<&Search> {
        self.prompt.as_ref()?.search.as_ref()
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
        (self.mode != Mode::Insert).then(|| self.cursor(text))
    }

    /// Where the cursor is for the user.
    pub(crate) fn cursor(&self, text: &Text) -> Pos {
        match self.mode {
            Mode::Visual(visual) => visual.head,
            _ => text.cursor(),
        }
    }

    /// Takes note if something else has moved the cursor, such as the mouse or the menu.
    pub(crate) fn follow(&mut self, text: &mut Text) {
        if self.seen == (text.anchor(), text.cursor()) {
            return;
        }
        self.typed.clear();
        self.column = None;
        self.prompt = None;
        // What was typed before belongs to another place.
        self.is_complete = false;
        self.again = None;
        if self.mode != Mode::Insert {
            let (anchor, cursor) = (text.anchor(), text.cursor());
            let buffer = text.buffer();
            // Of the two ends, the last one is behind the selection.
            let (anchor, head) = if anchor < cursor {
                (anchor, before(buffer, cursor))
            } else {
                (before(buffer, anchor), cursor)
            };
            self.mode = if text.selection().is_empty() {
                Mode::Normal
            } else {
                Mode::Visual(Visual {
                    anchor,
                    head,
                    has_lines: false,
                })
            };
        }
        self.rest(text);
    }

    fn note(&mut self, text: &Text) {
        self.seen = (text.anchor(), text.cursor());
    }

    /// Puts the cursor on a character, if the line has one. In visual mode, selects the text.
    fn rest(&mut self, text: &mut Text) {
        match self.mode {
            Mode::Normal => {
                let Pos { line, byte } = text.cursor();
                let content = text.buffer().line(line);
                if byte == content.len() {
                    let byte = columns::previous(content, byte);
                    text.set_cursor(Pos::new(line, byte));
                }
            }
            Mode::Insert => {}
            Mode::Visual(visual) => {
                let Range { start, end } = visual.range(text);
                if visual.head < visual.anchor {
                    text.select(end, start);
                } else {
                    text.select(start, end);
                }
            }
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
        self.message = None;
        if self.mode == Mode::Insert {
            return self.take(text, register, Input::Text(typed.to_owned()), 0);
        }
        // An input method can bring several at once.
        typed.chars().fold(None, |wish, sign| {
            let input = Input::Text(sign.to_string());
            self.take(text, register, input, 0).or(wish)
        })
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
        if signs(key, modifiers).is_some() || key == Key::Escape {
            self.message = None;
        }
        if matches!(key, Key::Escape | Key::OpenBracket)
            || self.mode == Mode::Insert
            || signs(key, modifiers).is_some()
        {
            return self.take(text, register, Input::Key(key, modifiers), page);
        }
        // Any other key of a command comes as a character too. Nothing of the rest changes the text.
        self.apply(text, register, &Input::Key(key, modifiers), page)
    }

    /// Does what was typed, and keeps it for [`Command::Repeat`].
    fn take(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        input: Input,
        page: usize,
    ) -> Option<Wish> {
        if self.mode == Mode::Normal && self.typed.is_empty() {
            self.recorded.clear();
            self.is_complete = true;
            self.version = text.buffer().version();
            self.keeps_change = false;
        }
        self.recorded.push(input.clone());
        let wish = self.apply(text, register, &input, page);
        let is_over = self.mode == Mode::Normal && self.typed.is_empty();
        if is_over && !self.keeps_change && self.version != text.buffer().version() {
            self.change.clear();
            if self.is_complete {
                self.change.append(&mut self.recorded);
            }
        }
        wish
    }

    fn apply(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        input: &Input,
        page: usize,
    ) -> Option<Wish> {
        match input {
            Input::Text(typed) if self.mode == Mode::Insert => text.type_text(typed),
            Input::Text(typed) if self.prompt.is_some() => self.extend_line(text, typed),
            Input::Text(typed) => {
                let sign = typed.chars().next()?;
                return self.add(text, register, sign);
            }
            Input::Key(key, modifiers) => {
                return self.apply_key(text, register, *key, *modifiers, page);
            }
        }
        self.note(text);
        None
    }

    fn apply_key(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        key: Key,
        modifiers: Modifiers,
        page: usize,
    ) -> Option<Wish> {
        // Command is for the shortcuts on macOS.
        let has_ctrl = modifiers.ctrl && !modifiers.mac_cmd;
        if self.prompt.is_some() {
            return self.press_in_line(text, key, has_ctrl);
        }
        if key == Key::Escape || has_ctrl && key == Key::OpenBracket {
            self.escape(text);
            return None;
        }
        if self.mode == Mode::Insert {
            self.press_in_insert(text, key, modifiers, page);
            self.note(text);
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
                self.go_to(text, pos);
            }
            self.rest(text);
            return None;
        }
        if has_ctrl && key == Key::R {
            self.undo(text, true);
            return None;
        }
        if modifiers.command && key == Key::A {
            // The menu has that too.
            text.select_all();
            self.follow(text);
            return None;
        }
        let signs = signs(key, modifiers)?;
        // An arrow is never the character that `f` looks for, and nothing that follows `g`.
        if key != Key::Enter && self.typed.ends_with(['f', 'F', 't', 'T', 'r', 'g']) {
            self.typed.clear();
        }
        let signs = signs.chars();
        signs.fold(None, |wish, sign| self.add(text, register, sign).or(wish))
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
                    self.again = None;
                }
                keys::press(text, key, modifiers, page);
            }
        }
    }

    /// Text from the clipboard, in the place of the selection or before the cursor.
    pub(crate) fn paste(&mut self, text: &mut Text, pasted: &str) {
        if self.prompt.is_some() {
            self.extend_line(text, pasted.lines().next().unwrap_or_default());
        } else {
            text.insert(pasted);
        }
    }

    fn press_in_line(&mut self, text: &mut Text, key: Key, has_ctrl: bool) -> Option<Wish> {
        let prompt = self.prompt.as_mut()?;
        match key {
            Key::Enter => return self.finish_line(text),
            Key::U if has_ctrl => prompt.line.clear(),
            Key::Backspace if !prompt.line.is_empty() => {
                let end = columns::previous(&prompt.line, prompt.line.len());
                prompt.line.truncate(end);
            }
            Key::Backspace | Key::Escape => {
                let from = prompt.from;
                self.prompt = None;
                self.go_to(text, from);
                self.rest(text);
                return None;
            }
            Key::OpenBracket if has_ctrl => {
                return self.press_in_line(text, Key::Escape, false);
            }
            _ => return None,
        }
        self.extend_line(text, "");
        None
    }

    /// Adds something to the line. A search shows at once where it leads.
    fn extend_line(&mut self, text: &mut Text, typed: &str) {
        let Some(prompt) = &mut self.prompt else {
            return;
        };
        prompt.line.push_str(typed);
        let Question::Search { is_back } = prompt.question else {
            return;
        };
        prompt.search = Search::new(&prompt.line);
        let from = prompt.from;
        let search = prompt.search.as_ref();
        let found = search.and_then(|search| find(text, search, from, is_back));
        self.go_to(text, found.unwrap_or(from));
        self.rest(text);
    }

    /// Does what the line says.
    fn finish_line(&mut self, text: &mut Text) -> Option<Wish> {
        let Prompt {
            question,
            line,
            from,
            search,
        } = self.prompt.take()?;
        let wish = match question {
            Question::Search { is_back } => {
                let last = self.search.take().map(|(search, _)| search);
                // Without a text, the last one counts.
                self.search = search.or(last).map(|search| (search, is_back));
                self.go_to(text, from);
                self.go(text, Motion::Match { is_reversed: false }, None);
                None
            }
            Question::Command if line.trim().is_empty() => None,
            Question::Command => match line::parse(&line) {
                Some(command) => self.run_line(text, command),
                None => {
                    self.message = Some(format!("Not a command: {}", line.trim()));
                    None
                }
            },
        };
        self.rest(text);
        wish
    }

    fn run_line(&mut self, text: &mut Text, command: LineCommand) -> Option<Wish> {
        match command {
            LineCommand::Save => return Some(Wish::Save),
            LineCommand::Close => return Some(Wish::Close),
            LineCommand::SaveAndClose => return Some(Wish::SaveAndClose),
            LineCommand::Discard => return Some(Wish::Discard),
            LineCommand::GoTo(line) => self.go(text, Motion::LastLine, Some(line.max(1))),
            LineCommand::LastLine => self.go(text, Motion::LastLine, None),
        }
        None
    }

    fn ask(&mut self, text: &mut Text, question: Question) {
        if question == Question::Command {
            self.end_visual(text);
        }
        self.prompt = Some(Prompt {
            question,
            line: String::new(),
            from: self.cursor(text),
            search: None,
        });
    }

    /// Back to normal mode.
    fn escape(&mut self, text: &mut Text) {
        self.typed.clear();
        if self.mode == Mode::Insert {
            self.type_again(text);
            self.leave(text);
            let Pos { line, byte } = text.cursor();
            let byte = columns::previous(text.buffer().line(line), byte);
            text.set_cursor(Pos::new(line, byte));
        } else {
            self.end_visual(text);
        }
        self.rest(text);
    }

    /// The cursor stays where it is.
    fn end_visual(&mut self, text: &mut Text) {
        text.set_cursor(self.cursor(text));
        self.mode = Mode::Normal;
    }

    /// Types what was typed in this insert mode once more, if there was a number before its command.
    fn type_again(&mut self, text: &mut Text) {
        let Some(Again {
            times,
            place,
            start,
        }) = self.again.take()
        else {
            return;
        };
        let recorded = self.recorded.get(start..).unwrap_or_default().to_vec();
        for _ in 1..times.min(MAX_REPEATED) {
            if let Place::LineBelow | Place::LineAbove = place {
                text.new_line();
            }
            for input in &recorded {
                match input {
                    Input::Text(typed) => text.type_text(typed),
                    Input::Key(Key::Escape | Key::OpenBracket, _) => {}
                    Input::Key(key, modifiers) => self.press_in_insert(text, *key, *modifiers, 1),
                }
            }
        }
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
        let is_visual = matches!(self.mode, Mode::Visual(_));
        let parsed = if is_visual {
            parse_visual(&self.typed)
        } else {
            parse(&self.typed)
        };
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
        let times = count.unwrap_or(1);
        if let Command::Move(motion) = command {
            self.go(text, motion, count);
            return None;
        }
        self.column = None;
        if let Command::Ask(question) = command {
            self.ask(text, question);
            return None;
        }
        if let Mode::Visual(visual) = self.mode {
            return self.run_visual(text, register, command, count, visual);
        }
        match command {
            Command::Operate(operator, part) => {
                let span = self.span(text, operator, part, count)?;
                return self.operate(text, register, operator, &span);
            }
            Command::Select { has_lines } => {
                let cursor = text.cursor();
                self.mode = Mode::Visual(Visual {
                    anchor: cursor,
                    head: cursor,
                    has_lines,
                });
            }
            Command::Insert(place) => {
                self.insert_at(text, place);
                self.again = Some(Again {
                    times,
                    place,
                    start: self.recorded.len(),
                });
            }
            Command::Replace(sign) => replace_signs(text, sign, times),
            Command::ChangeCase(case) => {
                if let Some(end) = next_places(text, times).pop() {
                    change_case(text, text.cursor()..end, case);
                }
            }
            Command::Join => join(text, times.max(2) - 1),
            Command::Put { is_before } => put(text, register, times, is_before),
            Command::Repeat => {
                self.repeat(text, register, times);
                self.keeps_change = true;
            }
            Command::Undo => {
                self.keeps_change = true;
                for _ in 0..times {
                    if !self.undo(text, false) {
                        break;
                    }
                }
            }
            Command::Line(line) => return self.run_line(text, line),
            Command::Move(_) | Command::Ask(_) | Command::SelectObject(_) | Command::SwapEnds => {}
        }
        None
    }

    /// The commands that mean something else for a selection.
    fn run_visual(
        &mut self,
        text: &mut Text,
        register: &mut Register,
        command: Command,
        count: Option<usize>,
        visual: Visual,
    ) -> Option<Wish> {
        let range = visual.range(text);
        match command {
            Command::Select { has_lines } if has_lines == visual.has_lines => {
                self.end_visual(text);
                return None;
            }
            Command::Select { has_lines } => {
                self.mode = Mode::Visual(Visual {
                    has_lines,
                    ..visual
                });
                return None;
            }
            Command::SwapEnds => {
                self.mode = Mode::Visual(Visual {
                    anchor: visual.head,
                    head: visual.anchor,
                    ..visual
                });
                return None;
            }
            Command::SelectObject(object) => {
                self.select_object(text, object, visual);
                return None;
            }
            _ => {}
        }
        // All others end the visual mode, and leave the cursor at the start.
        self.mode = Mode::Normal;
        text.set_cursor(range.start);
        let times = count.unwrap_or(1);
        match command {
            Command::Operate(operator @ (Operator::Indent | Operator::Unindent), _) => {
                let (first, last) = visual.ends();
                let lines = first.line..last.line + 1;
                // More levels than any screen shows are a mistake.
                text.shift(lines, times.min(100), operator == Operator::Unindent);
            }
            Command::Operate(operator, Part::Selection { has_lines }) => {
                let span = if has_lines || visual.has_lines {
                    let (first, last) = visual.ends();
                    Span::Lines(first.line, last.line)
                } else {
                    Span::Signs(range)
                };
                return self.operate(text, register, operator, &span);
            }
            Command::Replace(sign) => {
                let old = text.buffer().slice(range.clone());
                let signs = old.graphemes(true);
                let new = signs.map(|old| if old == "\n" { '\n' } else { sign });
                let new: String = new.collect();
                text.replace(range.clone(), &new);
                text.set_cursor(range.start);
            }
            Command::ChangeCase(case) => {
                change_case(text, range.clone(), case);
                text.set_cursor(range.start);
            }
            Command::Join => {
                let (first, last) = visual.ends();
                join(text, (last.line - first.line).max(1));
            }
            Command::Put { .. } => put_over(text, register, times, visual),
            _ => {}
        }
        None
    }

    fn select_object(&mut self, text: &Text, object: Object, visual: Visual) {
        let Some(span) = object.span(text, visual.head) else {
            return;
        };
        let selected = match span {
            // There is nothing between the brackets.
            Span::Signs(range) if range.is_empty() => return,
            Span::Signs(range) => Visual {
                anchor: range.start,
                head: before(text.buffer(), range.end),
                has_lines: false,
            },
            Span::Lines(first, last) => Visual {
                anchor: Pos::new(first, 0),
                head: Pos::new(last, 0),
                has_lines: true,
            },
        };
        self.mode = Mode::Visual(selected);
    }

    /// Does the last change again.
    fn repeat(&mut self, text: &mut Text, register: &mut Register, times: usize) {
        let change = self.change.clone();
        for _ in 0..times.min(MAX_REPEATED) {
            self.recorded.clear();
            for input in &change {
                self.recorded.push(input.clone());
                self.apply(text, register, input, 1);
            }
        }
    }

    /// Returns whether there was something.
    fn undo(&mut self, text: &mut Text, is_redo: bool) -> bool {
        self.mode = Mode::Normal;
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
        let from = self.cursor(text).line;
        let Some(target) = self.target(text, motion, count) else {
            return;
        };
        let last = last_line(text.buffer()).max(from);
        let target = if target.line > last {
            text.buffer().end_of_line(last)
        } else {
            target
        };
        match motion {
            Motion::Up | Motion::Down => {}
            Motion::LineEnd => self.column = Some(Column::End),
            _ => self.column = None,
        }
        self.go_to(text, target);
    }

    fn go_to(&mut self, text: &mut Text, mut target: Pos) {
        let Mode::Visual(visual) = &mut self.mode else {
            return text.set_cursor(target);
        };
        let line = text.buffer().line(target.line);
        // Only `$` selects the end of the line too.
        if target.byte == line.len() && !matches!(self.column, Some(Column::End)) {
            target.byte = columns::previous(line, target.byte);
        }
        visual.head = target;
    }

    /// Where a movement leads from the cursor.
    fn target(&mut self, text: &Text, motion: Motion, count: Option<usize>) -> Option<Pos> {
        let from = self.cursor(text);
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
            Motion::Match { is_reversed } => {
                let (search, is_back) = self.search.as_ref()?;
                let is_back = *is_back != is_reversed;
                let mut target = from;
                // More would only go round.
                for _ in 0..count.unwrap_or(1).min(MAX_REPEATED) {
                    let Some(found) = find(text, search, target, is_back) else {
                        self.message = Some("Not found".to_owned());
                        return None;
                    };
                    target = found;
                }
                Some(target)
            }
            Motion::SameWord { is_back } => {
                let line = text.buffer().line(from.line);
                let letters = |sign| Class::of(sign) == Class::Word;
                // The word at the cursor, or the next one in the line.
                let start = from.byte + line.get(from.byte..)?.find(letters)?;
                let word = text.word_at(Pos::new(from.line, start));
                let search = Search::word(&text.buffer().slice(word.clone()))?;
                let mut target = word.start;
                for _ in 0..count.unwrap_or(1).min(MAX_REPEATED) {
                    target = find(text, &search, target, is_back)?;
                }
                self.search = Some((search, is_back));
                Some(target)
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
        let cursor = self.cursor(text);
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
        part: Part,
        count: Option<usize>,
    ) -> Option<Span> {
        let (buffer, from) = (text.buffer(), text.cursor());
        let times = count.unwrap_or(1);
        let motion = match part {
            Part::Lines => {
                let last = from.line.saturating_add(times - 1);
                let last = last.min(last_line(buffer).max(from.line));
                return Some(Span::Lines(from.line, last));
            }
            Part::Object(object) => return object.span(text, from),
            Part::Way(motion) => motion,
            Part::Selection { .. } => return None,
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

impl Visual {
    /// The first character and the last one.
    fn ends(self) -> (Pos, Pos) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    fn range(self, text: &Text) -> Range<Pos> {
        let (first, last) = self.ends();
        if self.has_lines {
            return Pos::new(first.line, 0)..text.line_at(last.line).end;
        }
        first..after(text.buffer(), last)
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

/// The next match after a place, or the one before. Goes on at the other end of the text.
fn find(text: &Text, search: &Search, from: Pos, is_back: bool) -> Option<Pos> {
    let buffer = text.buffer();
    let found = if is_back {
        search.previous(buffer, from)
    } else {
        search.next(buffer, after(buffer, from))
    };
    found.map(|found| found.start)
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

fn change_case(text: &mut Text, range: Range<Pos>, case: Case) {
    let mut changed = String::new();
    for sign in text.buffer().slice(range.clone()).chars() {
        let is_lower = match case {
            Case::Other => sign.is_uppercase(),
            Case::Upper => false,
            Case::Lower => true,
        };
        if is_lower {
            changed.extend(sign.to_lowercase());
        } else {
            changed.extend(sign.to_uppercase());
        }
    }
    text.replace(range, &changed);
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

/// Puts in what was deleted or copied in the place of a selection, which takes its place in turn.
fn put_over(text: &mut Text, register: &mut Register, count: usize, visual: Visual) {
    let range = visual.range(text);
    let (first, last) = visual.ends();
    let span = if visual.has_lines {
        Span::Lines(first.line, last.line)
    } else {
        Span::Signs(range.clone())
    };
    let old = span.content(text);
    let mut new = mem::replace(register, old);
    text.group(true);
    if visual.has_lines {
        if !new.has_lines {
            new = Register {
                text: format!("{}\n", new.text),
                has_lines: true,
            };
        }
        // Before the old ones are gone, since there has to be a line to put them after.
        text.set_cursor(Pos::new(last.line, 0));
        put(text, &new, count, false);
        let cursor = text.cursor();
        text.replace(Pos::new(first.line, 0)..Pos::new(last.line + 1, 0), "");
        text.set_cursor(Pos::new(
            cursor.line + first.line - last.line - 1,
            cursor.byte,
        ));
    } else {
        let has_lines = new.has_lines;
        if has_lines {
            new = Register {
                text: format!("\n{}", new.text),
                has_lines: false,
            };
        }
        text.replace(range.clone(), "");
        text.set_cursor(range.start);
        put(text, &new, count, true);
        if has_lines {
            text.set_cursor(text_of_line(text.buffer(), range.start.line + 1));
        }
    }
    text.group(false);
}

#[cfg(test)]
#[path = "vim_tests.rs"]
mod vim_tests;
