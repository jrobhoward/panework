//! Where the characters of a line are on the screen, and steps from one to the next.
//!
//! The font gives all characters the same width, so a line is a row of columns. A tab goes on to the next column that is
//! a multiple of its width, and some characters, such as Chinese ones, need two columns.

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation as _};
use unicode_width::UnicodeWidthStr as _;

/// What a character is to the steps from word to word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Space,
    Word,
    Other,
}

impl Class {
    pub(crate) fn of(character: char) -> Self {
        if character.is_whitespace() {
            Self::Space
        } else if character.is_alphanumeric() || character == '_' {
            Self::Word
        } else {
            Self::Other
        }
    }
}

/// A character as the user sees it, which can consist of several `char`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell<'a> {
    pub(crate) text: &'a str,
    pub(crate) byte: usize,
    pub(crate) column: usize,
    pub(crate) width: usize,
}

/// The characters of a line with their columns.
pub(crate) fn cells(line: &str, tab: usize) -> impl Iterator<Item = Cell<'_>> {
    let mut column = 0;
    line.grapheme_indices(true).map(move |(byte, text)| {
        let width = width(text, column, tab);
        let cell = Cell {
            text,
            byte,
            column,
            width,
        };
        column += width;
        cell
    })
}

/// The characters that are in some columns, at least in part.
pub(crate) fn cells_in(
    line: &str,
    tab: usize,
    columns: Range<usize>,
) -> impl Iterator<Item = Cell<'_>> {
    // A very long line would take too long otherwise, since all characters before these have to be counted.
    let skipped = if is_simple(line) {
        columns.start.min(line.len())
    } else {
        0
    };
    cells(&line[skipped..], tab)
        .map(move |cell| Cell {
            byte: cell.byte + skipped,
            column: cell.column + skipped,
            ..cell
        })
        .take_while(move |cell| cell.column < columns.end)
        .filter(move |cell| cell.column + cell.width > columns.start)
}

/// Columns of a character that begins in `column`.
fn width(text: &str, column: usize, tab: usize) -> usize {
    if text == "\t" {
        let tab = tab.max(1);
        return tab - column % tab;
    }
    // Everything has to be somewhere, also what can't be seen.
    text.width().clamp(1, 2)
}

/// Whether each byte of the line is a character that takes one column.
fn is_simple(line: &str) -> bool {
    line.is_ascii() && !line.contains('\t')
}

/// The column in which the character at `byte` begins.
pub(crate) fn column_of(line: &str, byte: usize, tab: usize) -> usize {
    if is_simple(line) {
        return byte.min(line.len());
    }
    let mut end = 0;
    for cell in cells(line, tab) {
        if cell.byte >= byte {
            return cell.column;
        }
        end = cell.column + cell.width;
    }
    end
}

/// The character that covers a column, as its byte. The end of the line for a column beyond that.
pub(crate) fn byte_at(line: &str, column: usize, tab: usize) -> usize {
    if is_simple(line) {
        return column.min(line.len());
    }
    let found = cells(line, tab).find(|cell| cell.column + cell.width > column);
    found.map_or(line.len(), |cell| cell.byte)
}

/// The start of the next character, or the end of the line.
pub(crate) fn next(line: &str, byte: usize) -> usize {
    let mut cursor = GraphemeCursor::new(byte, line.len(), true);
    cursor
        .next_boundary(line, 0)
        .ok()
        .flatten()
        .unwrap_or(line.len())
}

/// The start of the character before, or of the line.
pub(crate) fn previous(line: &str, byte: usize) -> usize {
    let mut cursor = GraphemeCursor::new(byte, line.len(), true);
    cursor.prev_boundary(line, 0).ok().flatten().unwrap_or(0)
}

/// Where the text of a line begins after the spaces.
pub(crate) fn indentation(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

#[cfg(test)]
#[path = "columns_tests.rs"]
mod columns_tests;
