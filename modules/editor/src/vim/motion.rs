//! Where the movements of Vim lead.

use crate::buffer::{Buffer, Pos};
use crate::columns::{self, Class};
use crate::text::Text;

/// A way through the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    Left,
    Right,
    Up,
    Down,
    /// To the next word, as `w`. A big word consists of everything but spaces, as for `W`.
    Word {
        is_big: bool,
    },
    WordEnd {
        is_big: bool,
    },
    WordBack {
        is_big: bool,
    },
    LineStart,
    /// To the first character that is no space.
    LineText,
    LineEnd,
    /// To the text of a line below.
    NextLine,
    PreviousLine,
    /// To the line with the number that was typed, or else to the first one.
    FirstLine,
    LastLine,
    Sign(Sign),
    /// To the sign that was looked for last.
    SignAgain {
        is_back: bool,
    },
    Paragraph {
        is_back: bool,
    },
    /// To the bracket that belongs to the next one in the line.
    Bracket,
    /// To the next match of the last search, or the one before for a search that goes back.
    Match {
        is_reversed: bool,
    },
    /// To the next place with the word at the cursor.
    SameWord {
        is_back: bool,
    },
}

/// A character to look for in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sign {
    pub(super) wanted: char,
    pub(super) is_back: bool,
    /// Whether the way ends one character before, as for `t`.
    pub(super) stops_before: bool,
}

/// What an operator takes of the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Extent {
    /// Everything up to the character at the end, but not that one.
    Before,
    /// The character at the end too.
    With,
    /// All lines completely.
    Lines,
}

impl Motion {
    pub(super) fn extent(self) -> Extent {
        match self {
            Self::Up
            | Self::Down
            | Self::NextLine
            | Self::PreviousLine
            | Self::FirstLine
            | Self::LastLine => Extent::Lines,
            Self::WordEnd { .. } | Self::Bracket => Extent::With,
            Self::Sign(sign) if !sign.is_back => Extent::With,
            _ => Extent::Before,
        }
    }

    /// Where it leads from a place, `count` times. `None` if there is no such place. Some depend on what was done before,
    /// such as [`Motion::Down`] and [`Motion::Match`], so they lead nowhere here.
    pub(super) fn target(self, text: &Text, from: Pos, count: Option<usize>) -> Option<Pos> {
        let buffer = text.buffer();
        let times = count.unwrap_or(1);
        let Pos { line, byte } = from;
        let content = buffer.line(line);
        let target = match self {
            Self::Left => {
                let to = repeat(byte, times, |byte| columns::previous(content, byte));
                Pos::new(line, to)
            }
            Self::Right => {
                let to = repeat(byte, times, |byte| columns::next(content, byte));
                Pos::new(line, to)
            }
            Self::Up
            | Self::Down
            | Self::SignAgain { .. }
            | Self::Match { .. }
            | Self::SameWord { .. } => return None,
            Self::Word { is_big } => repeat(from, times, |pos| word(buffer, pos, is_big)),
            Self::WordEnd { is_big } => repeat(from, times, |pos| {
                word_end(buffer, after(buffer, pos), is_big)
            }),
            Self::WordBack { is_big } => repeat(from, times, |pos| word_back(buffer, pos, is_big)),
            Self::LineStart => Pos::new(line, 0),
            Self::LineText => text_of_line(buffer, line),
            Self::LineEnd => {
                let line = line.saturating_add(times - 1);
                buffer.end_of_line(line.min(last_line(buffer).max(from.line)))
            }
            Self::NextLine => {
                let below = line.saturating_add(times);
                if line >= last_line(buffer) {
                    return None;
                }
                text_of_line(buffer, below.min(last_line(buffer)))
            }
            Self::PreviousLine if line == 0 => return None,
            Self::PreviousLine => text_of_line(buffer, line.saturating_sub(times)),
            Self::FirstLine => text_of_line(buffer, (times - 1).min(last_line(buffer))),
            Self::LastLine => {
                let line = count.map_or(usize::MAX, |line| line - 1);
                text_of_line(buffer, line.min(last_line(buffer)))
            }
            Self::Sign(sign) => Pos::new(line, sign.find(content, byte, times)?),
            Self::Paragraph { is_back } => {
                repeat(from, times, |pos| paragraph(buffer, pos, is_back))
            }
            Self::Bracket => bracket(buffer, from)?,
        };
        Some(target)
    }
}

impl Sign {
    /// The same in the other direction.
    pub(super) fn reversed(self) -> Self {
        Self {
            is_back: !self.is_back,
            ..self
        }
    }

    fn find(self, line: &str, from: usize, times: usize) -> Option<usize> {
        let is_wanted = |(_, character): &(usize, char)| *character == self.wanted;
        if self.is_back {
            let found = line[..from].char_indices().rev().filter(is_wanted);
            let (byte, character) = found.clone().nth(times - 1)?;
            return Some(if self.stops_before {
                byte + character.len_utf8()
            } else {
                byte
            });
        }
        let start = columns::next(line, from);
        let rest = line[start..].char_indices();
        let byte = start + rest.filter(is_wanted).nth(times - 1)?.0;
        Some(if self.stops_before {
            columns::previous(line, byte)
        } else {
            byte
        })
    }
}

/// Goes on as long as it leads somewhere.
fn repeat<T: Copy + PartialEq>(from: T, times: usize, step: impl Fn(T) -> T) -> T {
    let mut place = from;
    for _ in 0..times {
        let next = step(place);
        if next == place {
            break;
        }
        place = next;
    }
    place
}

/// The last line for somebody who knows Vim. The empty one after the last line end is not there.
pub(super) fn last_line(buffer: &Buffer) -> usize {
    let last = buffer.last_line();
    if last > 0 && buffer.line(last).is_empty() {
        last - 1
    } else {
        last
    }
}

/// Where the text of a line begins after the spaces.
pub(super) fn text_of_line(buffer: &Buffer, line: usize) -> Pos {
    Pos::new(line, columns::indentation(buffer.line(line)))
}

/// The next character. The end of a line counts as one.
pub(super) fn after(buffer: &Buffer, pos: Pos) -> Pos {
    let line = buffer.line(pos.line);
    if pos.byte < line.len() {
        Pos::new(pos.line, columns::next(line, pos.byte))
    } else if pos.line < buffer.last_line() {
        Pos::new(pos.line + 1, 0)
    } else {
        pos
    }
}

/// The character before. The end of a line counts as one.
pub(super) fn before(buffer: &Buffer, pos: Pos) -> Pos {
    if pos.byte > 0 {
        Pos::new(pos.line, columns::previous(buffer.line(pos.line), pos.byte))
    } else if pos.line > 0 {
        buffer.end_of_line(pos.line - 1)
    } else {
        pos
    }
}

/// What is at a place. The end of a line is a space.
fn class(buffer: &Buffer, pos: Pos, is_big: bool) -> Class {
    let rest = buffer.line(pos.line).get(pos.byte..).unwrap_or_default();
    match rest.chars().next().map_or(Class::Space, Class::of) {
        Class::Space => Class::Space,
        _ if is_big => Class::Word,
        class => class,
    }
}

/// An empty line counts as a word.
fn is_empty_line(buffer: &Buffer, pos: Pos) -> bool {
    buffer.line(pos.line).is_empty()
}

/// Goes on from `pos` while `goes_on` says so, up to the end of the text.
fn forward(buffer: &Buffer, mut pos: Pos, goes_on: impl Fn(Pos) -> bool) -> Pos {
    let end = buffer.end();
    while pos < end && goes_on(pos) {
        pos = after(buffer, pos);
    }
    pos
}

fn word(buffer: &Buffer, from: Pos, is_big: bool) -> Pos {
    let here = class(buffer, from, is_big);
    let mut pos = from;
    if here == Class::Space {
        // So that it does not stay on an empty line.
        pos = after(buffer, pos);
    } else {
        pos = forward(buffer, pos, |pos| class(buffer, pos, is_big) == here);
    }
    forward(buffer, pos, |pos| {
        class(buffer, pos, is_big) == Class::Space && !is_empty_line(buffer, pos)
    })
}

/// The end of the word at a place, or of the next one. The last character belongs to it.
pub(super) fn word_end(buffer: &Buffer, from: Pos, is_big: bool) -> Pos {
    let start = forward(buffer, from, |pos| {
        class(buffer, pos, is_big) == Class::Space
    });
    let here = class(buffer, start, is_big);
    let end = forward(buffer, start, |pos| class(buffer, pos, is_big) == here);
    if end > start {
        before(buffer, end)
    } else {
        end
    }
}

fn word_back(buffer: &Buffer, from: Pos, is_big: bool) -> Pos {
    let mut pos = before(buffer, from);
    while pos > Pos::START
        && class(buffer, pos, is_big) == Class::Space
        && !is_empty_line(buffer, pos)
    {
        pos = before(buffer, pos);
    }
    let here = class(buffer, pos, is_big);
    while pos.byte > 0 && here != Class::Space {
        let previous = before(buffer, pos);
        if class(buffer, previous, is_big) != here {
            break;
        }
        pos = previous;
    }
    pos
}

/// The next empty line after some text, or the end.
fn paragraph(buffer: &Buffer, from: Pos, is_back: bool) -> Pos {
    let last = last_line(buffer).max(from.line);
    let is_empty = |line: usize| buffer.line(line).is_empty();
    let mut line = from.line;
    // First out of the empty lines, then to the next one.
    for stops_at_empty in [false, true] {
        while is_empty(line) != stops_at_empty {
            if is_back && line == 0 {
                return Pos::START;
            } else if !is_back && line == last {
                return buffer.end_of_line(last);
            }
            line = if is_back { line - 1 } else { line + 1 };
        }
    }
    Pos::new(line, 0)
}

const BRACKETS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

fn bracket(buffer: &Buffer, from: Pos) -> Option<Pos> {
    let rest = buffer.line(from.line).get(from.byte..)?;
    let mut signs = rest.char_indices();
    let (byte, (open, close), is_back) = signs.find_map(|(byte, sign)| {
        let mut pairs = BRACKETS.into_iter();
        let pair = pairs.find(|(open, close)| [*open, *close].contains(&sign))?;
        Some((byte, pair, sign == pair.1))
    })?;
    let from = Pos::new(from.line, from.byte + byte);
    if is_back {
        enclosing(buffer, from, open, close, true)
    } else {
        enclosing(buffer, after(buffer, from), open, close, false)
    }
}

/// The bracket around a place: the open one before it, or the closed one from there on.
pub(super) fn enclosing(
    buffer: &Buffer,
    from: Pos,
    open: char,
    close: char,
    is_back: bool,
) -> Option<Pos> {
    let (wanted, other) = if is_back {
        (open, close)
    } else {
        (close, open)
    };
    let mut depth = 0_usize;
    let mut check = |sign: char| {
        if sign == wanted && depth == 0 {
            return true;
        }
        if sign == wanted {
            depth -= 1;
        } else if sign == other {
            depth += 1;
        }
        false
    };
    if is_back {
        for line in (0..=from.line).rev() {
            let content = buffer.line(line);
            let content = if line == from.line {
                &content[..from.byte]
            } else {
                content
            };
            let mut signs = content.char_indices().rev();
            if let Some((byte, _)) = signs.find(|(_, sign)| check(*sign)) {
                return Some(Pos::new(line, byte));
            }
        }
        return None;
    }
    for line in from.line..=buffer.last_line() {
        let start = if line == from.line { from.byte } else { 0 };
        let mut signs = buffer.line(line)[start..].char_indices();
        if let Some((byte, _)) = signs.find(|(_, sign)| check(*sign)) {
            return Some(Pos::new(line, start + byte));
        }
    }
    None
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod motion_tests;
