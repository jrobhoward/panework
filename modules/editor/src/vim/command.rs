//! What the characters mean that somebody types in the normal mode of Vim.

use super::line::LineCommand;
use super::motion::{Motion, Sign};
use super::object::{Kind, Object};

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
    Operate(Operator, Part),
    /// Begins to select, or changes how. In visual mode, the same again ends it.
    Select {
        has_lines: bool,
    },
    SelectObject(Object),
    /// Goes on at the other end of the selection.
    SwapEnds,
    Insert(Place),
    Replace(char),
    ChangeCase(Case),
    Join,
    Put {
        is_before: bool,
    },
    Undo,
    /// Does the last change again, at another place.
    Repeat,
    /// Waits for a line: what to look for, or a [`LineCommand`].
    Ask(Question),
    /// The same as a line after `:`.
    Line(LineCommand),
}

/// What a line that is typed is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Question {
    Search { is_back: bool },
    Command,
}

/// What an operator works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// Whole lines, as for `dd`.
    Lines,
    Way(Motion),
    Object(Object),
    /// What is selected in visual mode.
    Selection {
        /// Whether all lines are meant completely, also if only a part of them is selected.
        has_lines: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Case {
    Other,
    Upper,
    Lower,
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

/// Reads a command from everything that was typed for it in normal mode.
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
        '~' => Command::ChangeCase(Case::Other),
        'v' => Command::Select { has_lines: false },
        'V' => Command::Select { has_lines: true },
        '.' => Command::Repeat,
        'Z' => match split(rest)?.0 {
            'Z' => Command::Line(LineCommand::SaveAndClose),
            'Q' => Command::Line(LineCommand::Discard),
            _ => return Err(Stop::Nothing),
        },
        'J' => Command::Join,
        'p' => Command::Put { is_before: false },
        'P' => Command::Put { is_before: true },
        'u' => Command::Undo,
        _ => match question(first) {
            Some(question) => Command::Ask(question),
            None => return operation(first, rest, count),
        },
    };
    Ok(Counted {
        count,
        command: simple,
    })
}

/// The same in visual mode, in which the operators wait for nothing.
pub(super) fn parse_visual(typed: &str) -> Result<Counted, Stop> {
    let (count, rest) = number(typed);
    let (first, rest) = split(rest)?;
    let operate = |operator, has_lines| Command::Operate(operator, Part::Selection { has_lines });
    let command = match first {
        'd' | 'x' => operate(Operator::Delete, false),
        'D' | 'X' => operate(Operator::Delete, true),
        'c' | 's' => operate(Operator::Change, false),
        'C' | 'S' | 'R' => operate(Operator::Change, true),
        'y' => operate(Operator::Yank, false),
        'Y' => operate(Operator::Yank, true),
        '>' => operate(Operator::Indent, true),
        '<' => operate(Operator::Unindent, true),
        'v' => Command::Select { has_lines: false },
        'V' => Command::Select { has_lines: true },
        'o' | 'O' => Command::SwapEnds,
        'i' | 'a' => Command::SelectObject(object(first, rest)?),
        'r' => Command::Replace(split(rest)?.0),
        '~' => Command::ChangeCase(Case::Other),
        'U' => Command::ChangeCase(Case::Upper),
        'u' => Command::ChangeCase(Case::Lower),
        'J' => Command::Join,
        'p' | 'P' => Command::Put { is_before: true },
        _ => match question(first) {
            Some(question) => Command::Ask(question),
            None => Command::Move(motion(first, rest)?),
        },
    };
    Ok(Counted { count, command })
}

fn question(sign: char) -> Option<Question> {
    match sign {
        '/' => Some(Question::Search { is_back: false }),
        '?' => Some(Question::Search { is_back: true }),
        ':' => Some(Question::Command),
        _ => None,
    }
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
    let part = match second {
        _ if second == first => Part::Lines,
        'i' | 'a' => Part::Object(object(second, rest)?),
        _ => Part::Way(motion(second, rest)?),
    };
    Ok(Counted {
        count,
        command: Command::Operate(operator, part),
    })
}

/// `first` is `i` for what is inside, and `a` for all of it.
fn object(first: char, rest: &str) -> Result<Object, Stop> {
    let sign = split(rest)?.0;
    let kind = match sign {
        'w' | 'W' => Kind::Word {
            is_big: sign == 'W',
        },
        '"' | '\'' | '`' => Kind::Quotes(sign),
        '(' | ')' | 'b' => Kind::Brackets('(', ')'),
        '{' | '}' | 'B' => Kind::Brackets('{', '}'),
        '[' | ']' => Kind::Brackets('[', ']'),
        '<' | '>' => Kind::Brackets('<', '>'),
        'p' => Kind::Paragraph,
        _ => return Err(Stop::Nothing),
    };
    Ok(Object {
        kind,
        is_around: first == 'a',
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
        'n' => Motion::Match { is_reversed: false },
        'N' => Motion::Match { is_reversed: true },
        '*' => Motion::SameWord { is_back: false },
        '#' => Motion::SameWord { is_back: true },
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
