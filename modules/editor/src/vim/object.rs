//! The parts of a text that commands such as `diw` and `ci(` are about.

use std::ops::Range;

use super::Span;
use super::motion::{after, enclosing, last_line};
use crate::buffer::{Buffer, Pos};
use crate::columns::{self, Class};
use crate::text::Text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Object {
    pub(super) kind: Kind,
    /// Whether what is around it belongs to it: brackets, quotes, or the spaces after a word.
    pub(super) is_around: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A big word consists of everything but spaces.
    Word {
        is_big: bool,
    },
    Quotes(char),
    Brackets(char, char),
    /// Lines up to the next empty one.
    Paragraph,
}

impl Object {
    /// The object at a place. `None` if there is none.
    pub(super) fn span(self, text: &Text, from: Pos) -> Option<Span> {
        let buffer = text.buffer();
        let Object { kind, is_around } = self;
        let line = buffer.line(from.line);
        let in_line = |Range { start, end }| {
            let pos = |byte| Pos::new(from.line, byte);
            Span::Signs(pos(start)..pos(end))
        };
        match kind {
            Kind::Word { is_big } => Some(in_line(word(line, from.byte, is_big, is_around))),
            Kind::Quotes(quote) => quotes(line, from.byte, quote, is_around).map(in_line),
            Kind::Brackets(open, close) => brackets(buffer, from, (open, close), is_around),
            Kind::Paragraph => Some(paragraph(buffer, from.line, is_around)),
        }
    }
}

/// Everything of the same class around a place.
fn run(line: &str, byte: usize, is_big: bool) -> Range<usize> {
    let class = |sign| match Class::of(sign) {
        Class::Other if is_big => Class::Word,
        class => class,
    };
    let (before, after) = line.split_at(byte);
    let Some(here) = after.chars().next().map(class) else {
        return byte..byte;
    };
    let is_other = |sign| class(sign) != here;
    let start = before.trim_end_matches(|sign| !is_other(sign)).len();
    start..byte + after.find(is_other).unwrap_or(after.len())
}

fn word(line: &str, byte: usize, is_big: bool, is_around: bool) -> Range<usize> {
    let here = run(line, byte, is_big);
    if !is_around {
        return here;
    }
    if line[here.clone()].starts_with(char::is_whitespace) {
        // The spaces belong to the word after them.
        return here.start..run(line, here.end, is_big).end;
    }
    with_spaces(line, here)
}

/// Adds the spaces after something, or else those before it.
fn with_spaces(line: &str, Range { start, end }: Range<usize>) -> Range<usize> {
    let rest = &line[end..];
    let spaces = columns::indentation(rest);
    if spaces > 0 {
        return start..end + spaces;
    }
    let before = line[..start].trim_end().len();
    // The indentation of a line stays.
    if before == 0 { start..end } else { before..end }
}

/// The text between two quotes in the line. If there is none at the place, the next one counts.
fn quotes(line: &str, byte: usize, quote: char, is_around: bool) -> Option<Range<usize>> {
    let mut is_escaped = false;
    let found = line.char_indices().filter(|(_, sign)| {
        let counts = *sign == quote && !is_escaped;
        is_escaped = *sign == '\\' && !is_escaped;
        counts
    });
    let places: Vec<usize> = found.map(|(byte, _)| byte).collect();
    let mut pairs = places.as_chunks::<2>().0.iter();
    let [open, close] = *pairs.find(|[_, close]| *close >= byte)?;
    let width = quote.len_utf8();
    Some(if is_around {
        with_spaces(line, open..close + width)
    } else {
        open + width..close
    })
}

fn brackets(
    buffer: &Buffer,
    from: Pos,
    (open, close): (char, char),
    is_around: bool,
) -> Option<Span> {
    let here = buffer.line(from.line)[from.byte..].chars().next();
    let start = if here == Some(open) {
        from
    } else {
        enclosing(buffer, from, open, close, true)?
    };
    let inner = after(buffer, start);
    let end = enclosing(buffer, inner, open, close, false)?;
    if is_around {
        return Some(Span::Signs(
            start..Pos::new(end.line, end.byte + close.len_utf8()),
        ));
    }
    let is_block = end.line > start.line
        && start.byte + open.len_utf8() == buffer.line(start.line).len()
        && end.byte <= columns::indentation(buffer.line(end.line));
    // The brackets of a block stay on lines of their own.
    Some(if is_block && end.line > start.line + 1 {
        Span::Lines(start.line + 1, end.line - 1)
    } else if is_block {
        Span::Signs(inner..inner)
    } else {
        Span::Signs(inner..end)
    })
}

fn paragraph(buffer: &Buffer, line: usize, is_around: bool) -> Span {
    let last = last_line(buffer).max(line);
    let is_empty = |line: usize| buffer.line(line).trim().is_empty();
    // The last line that is like the one after `line`.
    let run_end = |line: usize| {
        let here = is_empty(line);
        let same = (line..=last).take_while(|line| is_empty(*line) == here);
        same.last().unwrap_or(line)
    };
    let here = is_empty(line);
    let before = (0..=line).rev().take_while(|line| is_empty(*line) == here);
    let first = before.last().unwrap_or(line);
    let end = run_end(line);
    if !is_around {
        return Span::Lines(first, end);
    }
    if end < last {
        return Span::Lines(first, run_end(end + 1));
    }
    // At the end of the text, the empty lines before it.
    let empty = (0..first).rev().take_while(|line| is_empty(*line));
    Span::Lines(empty.last().unwrap_or(first), end)
}

#[cfg(test)]
#[path = "object_tests.rs"]
mod object_tests;
