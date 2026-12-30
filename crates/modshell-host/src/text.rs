//! Cleans texts that come from modules, so that they fit where the shell shows them.

/// Longest label or title that is shown, in characters.
const MAX_LABEL: usize = 60;

/// A label or title, in one line.
pub(crate) fn shorten(label: &str) -> String {
    one_line(label, MAX_LABEL)
}

/// Without control characters, and with at most `max` characters.
pub(crate) fn one_line(text: &str, max: usize) -> String {
    cut(text.chars().filter(|c| !c.is_control()), max)
}

/// Like [`one_line`], but keeps line breaks.
pub(crate) fn lines(text: &str, max: usize) -> String {
    let is_kept = |c: &char| *c == '\n' || !c.is_control();
    cut(text.chars().filter(is_kept), max)
}

fn cut(mut chars: impl Iterator<Item = char>, max: usize) -> String {
    let mut short: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod text_tests;
