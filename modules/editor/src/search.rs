//! Finding text. A match is always within one line.

use std::ops::Range;

use crate::buffer::{Buffer, Pos};
use crate::columns::Class;

/// What the user looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Search {
    /// In lower case if the case does not matter. Never empty.
    wanted: Vec<char>,
    ignores_case: bool,
    /// Whether a match must not be a part of a word.
    is_word: bool,
}

impl Search {
    /// The case matters only if `text` has a capital letter. `None` if there is nothing to look for.
    pub(crate) fn new(text: &str) -> Option<Self> {
        let ignores_case = !text.chars().any(char::is_uppercase);
        let wanted: Vec<char> = if ignores_case {
            text.chars().flat_map(char::to_lowercase).collect()
        } else {
            text.chars().collect()
        };
        (!wanted.is_empty()).then_some(Self {
            wanted,
            ignores_case,
            is_word: false,
        })
    }

    /// Finds `word` with the same case, but not as a part of another one.
    pub(crate) fn word(word: &str) -> Option<Self> {
        let wanted: Vec<char> = word.chars().collect();
        (!wanted.is_empty()).then_some(Self {
            wanted,
            ignores_case: false,
            is_word: true,
        })
    }

    /// Length of the match at the start of `text`, in bytes.
    fn match_at(&self, text: &str) -> Option<usize> {
        let mut wanted = self.wanted.iter();
        for (byte, character) in text.char_indices() {
            if wanted.as_slice().is_empty() {
                return Some(byte);
            }
            if self.ignores_case {
                // One letter can have several in lower case.
                for lower in character.to_lowercase() {
                    if wanted.next() != Some(&lower) {
                        return None;
                    }
                }
            } else if wanted.next() != Some(&character) {
                return None;
            }
        }
        wanted.as_slice().is_empty().then_some(text.len())
    }

    /// The matches in a line, as bytes. They don't overlap.
    pub(crate) fn in_line<'a>(&'a self, line: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        let mut end = 0;
        line.char_indices().filter_map(move |(start, _)| {
            if start < end {
                return None;
            }
            let length = self.match_at(&line[start..])?;
            let (before, after) = (&line[..start], &line[start + length..]);
            let ends = [before.chars().next_back(), after.chars().next()];
            let is_letter = |sign: &char| Class::of(*sign) == Class::Word;
            if self.is_word && ends.iter().flatten().any(is_letter) {
                return None;
            }
            end = start + length;
            Some(start..end)
        })
    }

    /// The first match that begins at `from` or after it. Goes on at the start of the text after its end.
    pub(crate) fn next(&self, buffer: &Buffer, from: Pos) -> Option<Range<Pos>> {
        let count = buffer.lines().len();
        // The first line comes again at the end, for what is before `from`.
        (0..=count).find_map(|step| {
            let line = (from.line + step) % count;
            let mut matches = self.in_line(buffer.line(line));
            let found = matches.find(|found| step > 0 || found.start >= from.byte)?;
            Some(Pos::new(line, found.start)..Pos::new(line, found.end))
        })
    }

    /// The last match that begins before `from`. Goes on at the end of the text before its start.
    pub(crate) fn previous(&self, buffer: &Buffer, from: Pos) -> Option<Range<Pos>> {
        let count = buffer.lines().len();
        (0..=count).find_map(|step| {
            let line = (from.line + count - step % count) % count;
            let matches = self.in_line(buffer.line(line));
            let found = matches
                .filter(|found| step > 0 || found.start < from.byte)
                .last()?;
            Some(Pos::new(line, found.start)..Pos::new(line, found.end))
        })
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod search_tests;
