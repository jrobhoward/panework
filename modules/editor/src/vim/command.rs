//! What the characters mean that somebody types in the normal mode of Vim.

use super::motion::{Motion, Sign};

/// For two keys that type no character.
pub(super) const ENTER: &str = "\n";
pub(super) const BACKSPACE: &str = "\u{8}";

/// Largest number that can be typed before a command.
const MAX_COUNT: usize = 1_000_000_000;

/// A command, with the number that was typed before it. That is never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Counted {
    pub(super) count: Option<usize>,
    pub(super) command: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Command {
    Move(Motion),
    /// Does something to the text on the way, or to whole lines for `None`.
    Operate(Operator, Option<Motion>),
    Insert(Place),
    Replace(char),
    SwitchCase,
    Join,
    Put {
        is_before: bool,
    },
    Undo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operator {
    Delete,
    /// Deletes, and goes on in insert mode.
    Change,
    Yank,
    Indent,
    Unindent,
}

/// Where the insert mode begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Here,
    After,
    LineText,
    LineEnd,
    LineBelow,
    LineAbove,
}

/// Why there is no command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    /// Something is missing that can still come.
    More,
    /// This means nothing.
    Nothing,
}

/// Reads a command from everything that was typed for it.
pub(super) fn parse(typed: &str) -> Result<Counted, Stop> {
    let (count, rest) = number(typed);
    let (first, rest) = split(rest)?;
    let simple = match first {
        'i' => Command::Insert(Place::Here),
        'a' => Command::Insert(Place::After),
        'I' => Command::Insert(Place::LineText),
        'A' => Command::Insert(Place::LineEnd),
        'o' => Command::Insert(Place::LineBelow),
        'O' => Command::Insert(Place::LineAbove),
        'r' => Command::Replace(split(rest)?.0),
        '~' => Command::SwitchCase,
        'J' => Command::Join,
        'p' => Command::Put { is_before: false },
        'P' => Command::Put { is_before: true },
        'u' => Command::Undo,
        _ => return operation(first, rest, count),
    };
    Ok(Counted {
        count,
        command: simple,
    })
}

/// An operator with its way, or only a way.
fn operation(first: char, rest: &str, count: Option<usize>) -> Result<Counted, Stop> {
    // Short for others.
    let (first, rest) = match first {
        'x' => ('d', "l"),
        'X' => ('d', "h"),
        'D' => ('d', "$"),
        'C' => ('c', "$"),
        's' => ('c', "l"),
        'S' => ('c', "c"),
        'Y' => ('y', "y"),
        _ => (first, rest),
    };
    let operator = match first {
        'd' => Operator::Delete,
        'c' => Operator::Change,
        'y' => Operator::Yank,
        '>' => Operator::Indent,
        '<' => Operator::Unindent,
        _ => {
            let command = Command::Move(motion(first, rest)?);
            return Ok(Counted { count, command });
        }
    };
    let (more, rest) = number(rest);
    let count = match (count, more) {
        (Some(one), Some(other)) => Some(one.saturating_mul(other).min(MAX_COUNT)),
        (one, other) => one.or(other),
    };
    let (second, rest) = split(rest)?;
    let way = if second == first {
        None
    } else {
        Some(motion(second, rest)?)
    };
    Ok(Counted {
        count,
        command: Command::Operate(operator, way),
    })
}

fn motion(first: char, rest: &str) -> Result<Motion, Stop> {
    let sign = |is_back, stops_before| {
        let (wanted, _) = split(rest)?;
        Ok(Motion::Sign(Sign {
            wanted,
            is_back,
            stops_before,
        }))
    };
    let motion = match first {
        'h' | '\u{8}' => Motion::Left,
        'l' | ' ' => Motion::Right,
        'j' => Motion::Down,
        'k' => Motion::Up,
        'w' | 'W' => Motion::Word {
            is_big: first == 'W',
        },
        'e' | 'E' => Motion::WordEnd {
            is_big: first == 'E',
        },
        'b' | 'B' => Motion::WordBack {
            is_big: first == 'B',
        },
        '0' => Motion::LineStart,
        '^' => Motion::LineText,
        '$' => Motion::LineEnd,
        '+' | '\n' => Motion::NextLine,
        '-' => Motion::PreviousLine,
        'g' => match split(rest)?.0 {
            'g' => Motion::FirstLine,
            _ => return Err(Stop::Nothing),
        },
        'G' => Motion::LastLine,
        'f' => sign(false, false)?,
        'F' => sign(true, false)?,
        't' => sign(false, true)?,
        'T' => sign(true, true)?,
        ';' => Motion::SignAgain { is_back: false },
        ',' => Motion::SignAgain { is_back: true },
        '{' => Motion::Paragraph { is_back: true },
        '}' => Motion::Paragraph { is_back: false },
        '%' => Motion::Bracket,
        _ => return Err(Stop::Nothing),
    };
    Ok(motion)
}

fn split(typed: &str) -> Result<(char, &str), Stop> {
    let mut signs = typed.chars();
    let first = signs.next().ok_or(Stop::More)?;
    Ok((first, signs.as_str()))
}

/// The number at the start. It can't begin with 0, which is a command.
fn number(typed: &str) -> (Option<usize>, &str) {
    let end = typed.find(|sign: char| !sign.is_ascii_digit());
    let (digits, rest) = typed.split_at(end.unwrap_or(typed.len()));
    if digits.is_empty() || digits.starts_with('0') {
        return (None, typed);
    }
    let number = digits.parse().unwrap_or(MAX_COUNT).min(MAX_COUNT);
    (Some(number), rest)
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod command_tests;
