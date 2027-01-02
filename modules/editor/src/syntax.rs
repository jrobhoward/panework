//! Colours for the parts of a text, by the language of its file.
//!
//! What a line means can depend on all lines before it, such as the start of a long comment. So the state before each line
//! is kept, up to the last line that was needed. A change only makes those after it unknown.

mod language;
mod lexer;

use std::ops::Range;
use std::path::Path;

use panework::egui::{Color32, Visuals};

use self::language::Language;
use self::lexer::{State, read};
use crate::buffer::Buffer;
use crate::text::Text;

pub(crate) use self::lexer::Token;

/// How many bytes are read in one frame for their state only. More follow in the next ones.
const MAX_READ: usize = 96 * 1024;
/// What a line costs at least, in bytes.
const MIN_COST: usize = 16;
/// Longest part of a line that counts for what goes on in the next one, in bytes.
const MAX_LINE: usize = 100_000;
/// Longest part of a line with colours, in bytes.
const MAX_COLORED: usize = 2_000;

/// A part of a line, in bytes.
pub(crate) type Part = (Range<usize>, Token);

/// What is known of a text.
#[derive(Debug, Default)]
pub(crate) struct Syntax {
    language: Option<&'static Language>,
    /// What goes on from before each line. Those that are missing at the end are not known.
    states: Vec<State>,
}

impl Syntax {
    /// Follows the name of the file, which can change when it is saved.
    pub(crate) fn set_path(&mut self, path: Option<&Path>) {
        let language = path.and_then(Language::of);
        if self.language != language {
            self.language = language;
            self.states.clear();
        }
    }

    /// Takes note of what has changed in the text. Call it before the lines are asked for.
    pub(crate) fn follow(&mut self, text: &mut Text) {
        if let Some(line) = text.take_changed() {
            // What is before the changed line is the same.
            self.states.truncate(line + 1);
        }
    }

    /// Finds out what goes on from before a line. Returns `false` if that takes more than one frame.
    pub(crate) fn reach(&mut self, buffer: &Buffer, line: usize) -> bool {
        let Some(language) = self.language else {
            return true;
        };
        let line = line.min(buffer.last_line());
        if self.states.is_empty() {
            self.states.push(State::Plain);
        }
        let start = self.states.len() - 1;
        let mut state = self.states.last().copied().unwrap_or_default();
        let mut bytes = 0;
        for content in buffer.lines().iter().take(line).skip(start) {
            let content = up_to(content, MAX_LINE);
            state = read(language, content, state, &mut |_, _| {});
            self.states.push(state);
            bytes += content.len().max(MIN_COST);
            if bytes >= MAX_READ {
                break;
            }
        }
        line < self.states.len()
    }

    /// The parts of a line that have a colour, in order. None before [`Syntax::reach`] is done.
    pub(crate) fn parts(&self, buffer: &Buffer, line: usize) -> Vec<Part> {
        let mut parts = Vec::new();
        if let (Some(language), Some(state)) = (self.language, self.states.get(line)) {
            let content = up_to(buffer.line(line), MAX_COLORED);
            read(language, content, *state, &mut |range, token| {
                parts.push((range, token));
            });
        }
        parts
    }
}

fn up_to(line: &str, bytes: usize) -> &str {
    &line[..line.floor_char_boundary(bytes)]
}

/// The colour of a text that is no [`Token`]. The one of egui is a grey, which looks like a comment.
pub(crate) fn usual(visuals: &Visuals) -> Color32 {
    Color32::from_gray(if visuals.dark_mode { 215 } else { 30 })
}

/// One colour for each [`Token`], in its order. All have a contrast of 4.5 or more to the background of the text.
const LIGHT: [Color32; 6] = [
    Color32::from_rgb(0x69, 0x74, 0x7f),
    Color32::from_rgb(0x1a, 0x70, 0x3a),
    Color32::from_rgb(0xa6, 0x4b, 0x00),
    Color32::from_rgb(0x8a, 0x2b, 0xb8),
    Color32::from_rgb(0x00, 0x6b, 0x80),
    Color32::from_rgb(0x1a, 0x5f, 0xb4),
];
const DARK: [Color32; 6] = [
    Color32::from_rgb(0x7f, 0x8a, 0x95),
    Color32::from_rgb(0x8f, 0xce, 0x8f),
    Color32::from_rgb(0xf0, 0xa8, 0x6a),
    Color32::from_rgb(0xd5, 0x9b, 0xf0),
    Color32::from_rgb(0x6c, 0xc7, 0xd6),
    Color32::from_rgb(0x82, 0xb6, 0xf5),
];

impl Token {
    pub(crate) fn color(self, visuals: &Visuals) -> Color32 {
        let colors = if visuals.dark_mode { DARK } else { LIGHT };
        colors[self as usize]
    }
}

#[cfg(test)]
#[path = "syntax_tests.rs"]
mod syntax_tests;
