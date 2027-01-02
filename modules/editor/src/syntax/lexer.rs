//! Finds the parts of a line that have a colour.

use std::ops::Range;

use super::language::{BlockComment, Language, Quotes, Style};
use crate::columns;

/// What a part of a text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token {
    Comment,
    Text,
    /// A number, or a word such as `true`.
    Value,
    Keyword,
    Type,
    /// The name of a value in a file with settings, a heading, an attribute, or a variable of a shell.
    Name,
}

/// What goes on from the line before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    Plain,
    /// In this many block comments, one in the other.
    Comment(u8),
    /// In the quotes with this number.
    Text(u8),
    /// In a raw string of Rust that ends with a quote and this many `#`.
    Raw(u8),
    /// In code within Markdown, that ends with this sign.
    Fence(char),
    /// Between the name of a tag and its end.
    Tag,
}

/// Goes through a line, and tells each part with a colour to `found`, in order. Returns what goes on in the next line.
pub(super) fn read(
    language: &Language,
    line: &str,
    state: State,
    found: &mut impl FnMut(Range<usize>, Token),
) -> State {
    if language.style == Style::Markdown {
        return markdown(line, state, found);
    }
    let mut reader = Reader {
        language,
        line,
        byte: 0,
        found,
    };
    reader.read(state)
}

struct Reader<'a, F> {
    language: &'a Language,
    line: &'a str,
    byte: usize,
    found: &'a mut F,
}

impl<F: FnMut(Range<usize>, Token)> Reader<'_, F> {
    fn rest(&self) -> &str {
        &self.line[self.byte..]
    }

    /// Goes on by some bytes, which are a token.
    fn take(&mut self, length: usize, token: Token) {
        let start = self.byte;
        self.byte += length;
        if length > 0 {
            (self.found)(start..self.byte, token);
        }
    }

    fn skip(&mut self) {
        self.byte = next_char(self.line, self.byte);
    }

    fn read(&mut self, state: State) -> State {
        let mut is_in_tag = state == State::Tag;
        let goes_on = match state {
            State::Comment(depth) => self.comment(depth, 0),
            State::Text(number) => {
                let quotes = self.language.quotes.get(usize::from(number));
                quotes.and_then(|quotes| self.text(quotes, number, 0))
            }
            State::Raw(signs) => self.raw(signs, 0),
            State::Plain | State::Fence(_) | State::Tag => None,
        };
        if let Some(state) = goes_on {
            return state;
        }
        if self.language.style == Style::Tags && matches!(state, State::Text(_)) {
            // Only tags have quotes.
            is_in_tag = true;
        }
        if let Style::Names(sign) = self.language.style
            && self.byte == 0
        {
            self.name(sign);
        }
        while self.byte < self.line.len() {
            let goes_on = if self.language.style == Style::Tags {
                self.tags(&mut is_in_tag)
            } else {
                self.code()
            };
            if let Some(state) = goes_on {
                return state;
            }
        }
        if is_in_tag { State::Tag } else { State::Plain }
    }

    /// Reads a part. Returns what goes on in the next line, if that is so.
    fn code(&mut self) -> Option<State> {
        let language = self.language;
        let rest = self.rest();
        let first = rest.chars().next()?;
        let before = self.line[..self.byte].chars().next_back();
        if let Some(BlockComment { open, .. }) = &language.block_comment
            && rest.starts_with(open)
        {
            return self.comment(1, open.len());
        }
        let mut comments = language.line_comments.iter();
        let is_start = before.is_none_or(char::is_whitespace);
        if (is_start || !language.needs_space_before_comments)
            && comments.any(|sign| rest.starts_with(sign))
        {
            self.take(rest.len(), Token::Comment);
            return None;
        }
        if language.style == Style::Rust
            && let Some(length) = raw_start(rest)
        {
            let signs = u8::try_from(length - 1 - rest.find('r').unwrap_or(0) - 1);
            return self.raw(signs.unwrap_or(u8::MAX), length);
        }
        if language.style == Style::Rust && first == '\'' {
            self.quote_of_rust();
            return None;
        }
        let mut all = language.quotes.iter().zip(0..);
        if let Some((quotes, number)) = all.find(|(quotes, _)| rest.starts_with(quotes.open)) {
            return self.text(quotes, number, quotes.open.len());
        }
        let mut names = language.names.iter();
        if let Some(sign) = names.find(|sign| rest.starts_with(**sign)) {
            self.named(sign);
            return None;
        }
        if first.is_ascii_digit() {
            self.take(number(rest), Token::Value);
        } else if is_letter(first) {
            self.word();
        } else {
            self.skip();
        }
        None
    }

    /// In a comment. `start` is how much of the rest belongs to its start.
    fn comment(&mut self, depth: u8, start: usize) -> Option<State> {
        let BlockComment { open, close, nests } = self.language.block_comment.as_ref()?;
        let rest = self.rest();
        let (mut depth, mut end) = (depth, start);
        while depth > 0 {
            let after = &rest[end..];
            let Some(closes) = after.find(close) else {
                // It can begin again, but not end.
                let more = if *nests {
                    after.matches(open).count()
                } else {
                    0
                };
                let more = u8::try_from(more).unwrap_or(u8::MAX);
                self.take(rest.len(), Token::Comment);
                return Some(State::Comment(depth.saturating_add(more)));
            };
            match after.find(open).filter(|opens| *nests && *opens < closes) {
                Some(opens) => {
                    depth = depth.saturating_add(1);
                    end += opens + open.len();
                }
                None => {
                    depth -= 1;
                    end += closes + close.len();
                }
            }
        }
        self.take(end, Token::Comment);
        None
    }

    /// In quotes. `start` is the length of the open ones.
    fn text(&mut self, quotes: &Quotes, number: u8, start: usize) -> Option<State> {
        let rest = self.rest();
        let mut is_escaped = false;
        for (byte, sign) in rest[start..].char_indices() {
            if is_escaped {
                is_escaped = false;
            } else if sign == '\\' && quotes.has_escapes {
                is_escaped = true;
            } else if rest[start + byte..].starts_with(quotes.close) {
                let end = start + byte + quotes.close.len();
                let is_name = match self.language.style {
                    Style::Names(sign) => rest[end..].trim_start().starts_with(sign),
                    _ => false,
                };
                let token = if is_name { Token::Name } else { Token::Text };
                self.take(end, token);
                return None;
            }
        }
        self.take(rest.len(), Token::Text);
        // A `\` at the end of the line leads to the next one.
        (quotes.has_lines || is_escaped).then_some(State::Text(number))
    }

    fn raw(&mut self, signs: u8, start: usize) -> Option<State> {
        let close = format!("\"{}", "#".repeat(signs.into()));
        let rest = self.rest();
        if let Some(end) = rest[start..].find(&close) {
            self.take(start + end + close.len(), Token::Text);
            return None;
        }
        self.take(rest.len(), Token::Text);
        Some(State::Raw(signs))
    }

    /// A character, or a lifetime.
    fn quote_of_rust(&mut self) {
        let rest = self.rest();
        let inner = &rest[1..];
        let length = if inner.starts_with('\\') {
            // Something like `'\u{e9}'`.
            inner
                .get(2..)
                .and_then(|after| after.find('\''))
                .map(|end| end + 4)
        } else {
            let end = next_char(inner, 0);
            inner[end..].starts_with('\'').then_some(end + 2)
        };
        match length {
            Some(length) => self.take(length, Token::Text),
            None => self.take(1 + word_length(inner), Token::Type),
        }
    }

    /// A name after a sign, such as an attribute of Rust or a variable of a shell.
    fn named(&mut self, sign: &str) {
        let rest = self.rest();
        let after = &rest[sign.len()..];
        let closes = match sign.chars().next_back() {
            Some('{') => Some('}'),
            Some('(') => Some(')'),
            _ if after.starts_with('[') && self.language.style == Style::Rust => Some(']'),
            _ => None,
        };
        let length = match closes {
            Some(close) => after.find(close).map_or(after.len(), |end| end + 1),
            None => word_length(after),
        };
        if length == 0 {
            return self.skip();
        }
        self.take(sign.len() + length, Token::Name);
    }

    fn word(&mut self) {
        let language = self.language;
        let rest = self.rest();
        let word = &rest[..word_length(rest)];
        let is_one_of = |words: &[&str]| {
            if language.ignores_case {
                words.iter().any(|one| one.eq_ignore_ascii_case(word))
            } else {
                words.contains(&word)
            }
        };
        let length = word.len();
        if is_one_of(language.values) {
            self.take(length, Token::Value);
        } else if is_one_of(language.keywords) {
            self.take(length, Token::Keyword);
        } else if language.has_types && word.starts_with(char::is_uppercase) {
            self.take(length, Token::Type);
        } else {
            self.byte += length;
        }
    }

    /// The name before the first `=` or `:` of a line, or a line such as `[section]`.
    fn name(&mut self, sign: char) {
        let text = self.line.trim_start();
        let start = self.line.len() - text.len();
        if sign == '=' && text.starts_with('[') {
            let end = text.rfind(']').map_or(text.len(), |end| end + 1);
            self.byte = start;
            return self.take(end, Token::Name);
        }
        // In YAML, a list can have names too.
        let signs = text.len() - text.trim_start_matches(['-', ' ']).len();
        let (start, text) = (start + signs, &text[signs..]);
        let is_name =
            |sign: char| is_letter(sign) || sign.is_ascii_digit() || "-. /".contains(sign);
        let length = text.find(|sign| !is_name(sign)).unwrap_or(text.len());
        let after = &text[length..];
        // `a::b` in a selector of CSS is none.
        let is_double = after.starts_with("::");
        if length > 0 && after.starts_with(sign) && !is_double {
            self.byte = start;
            self.take(text[..length].trim_end().len(), Token::Name);
        }
    }

    fn tags(&mut self, is_in_tag: &mut bool) -> Option<State> {
        let rest = self.rest();
        if *is_in_tag {
            let first = rest.chars().next()?;
            let mut all = self.language.quotes.iter().zip(0..);
            if let Some((quotes, number)) = all.find(|(quotes, _)| rest.starts_with(quotes.open)) {
                return self.text(quotes, number, quotes.open.len());
            }
            if first == '>' || rest.starts_with("/>") || rest.starts_with("?>") {
                *is_in_tag = false;
                let end = rest.find('>').map_or(1, |end| end + 1);
                self.take(end, Token::Keyword);
            } else if is_letter(first) {
                self.take(tag_length(rest), Token::Name);
            } else {
                self.skip();
            }
            return None;
        }
        // The next tag, comment or sign such as `&amp;`.
        let Some(start) = rest.find(['<', '&']) else {
            self.byte = self.line.len();
            return None;
        };
        self.byte += start;
        let rest = self.rest();
        if let Some(BlockComment { open, .. }) = &self.language.block_comment
            && rest.starts_with(open)
        {
            return self.comment(1, open.len());
        }
        if let Some(after) = rest.strip_prefix('&') {
            let name = after.strip_prefix('#').unwrap_or(after);
            let length = after.len() - name.len() + word_length(name);
            if after[length..].starts_with(';') {
                self.take(length + 2, Token::Value);
            } else {
                self.byte += 1;
            }
            return None;
        }
        let signs = rest.len() - rest.trim_start_matches(['<', '/', '?', '!']).len();
        let length = tag_length(&rest[signs..]);
        if length == 0 {
            self.byte += signs;
            return None;
        }
        *is_in_tag = true;
        self.take(signs + length, Token::Keyword);
        None
    }
}

fn markdown(line: &str, state: State, found: &mut impl FnMut(Range<usize>, Token)) -> State {
    let start = columns::indentation(line);
    let text = &line[start..];
    let fence = ['`', '~'].into_iter().find(|sign| {
        let signs = text.chars().take_while(|one| one == sign);
        signs.count() >= 3
    });
    if let State::Fence(sign) = state {
        if !line.is_empty() {
            found(0..line.len(), Token::Text);
        }
        // Only the same signs, and nothing else, end it.
        let is_end = fence == Some(sign) && text.trim_end().chars().all(|one| one == sign);
        return if is_end { State::Plain } else { state };
    }
    if let Some(sign) = fence {
        found(0..line.len(), Token::Text);
        return State::Fence(sign);
    }
    let heading = text.trim_start_matches('#');
    let signs = text.len() - heading.len();
    if (1..=6).contains(&signs) && (heading.is_empty() || heading.starts_with(' ')) {
        found(0..line.len(), Token::Name);
        return State::Plain;
    }
    if text.starts_with('>') {
        found(0..line.len(), Token::Comment);
        return State::Plain;
    }
    let mut byte = start;
    let digits = text.len()
        - text
            .trim_start_matches(|sign: char| sign.is_ascii_digit())
            .len();
    let marker = if digits > 0 && text[digits..].starts_with(". ") {
        digits + 1
    } else {
        usize::from(text.starts_with("- ") || text.starts_with("* ") || text.starts_with("+ "))
    };
    if marker > 0 {
        found(start..start + marker, Token::Keyword);
        byte += marker;
    }
    // Code between backticks, and the targets of links.
    while let Some(next) = line[byte..].find(['`', ']']) {
        let open = byte + next;
        let rest = &line[open..];
        if rest.starts_with("](")
            && let Some(end) = rest.find(')')
        {
            found(open + 1..open + end + 1, Token::Value);
            byte = open + end + 1;
            continue;
        }
        let signs = rest.len() - rest.trim_start_matches('`').len();
        let after = open + signs.max(1);
        let close = (signs > 0).then(|| line[after..].find(&rest[..signs]));
        if let Some(close) = close.flatten() {
            byte = after + close + signs;
            found(open..byte, Token::Text);
        } else {
            byte = after;
        }
    }
    State::Plain
}

/// Length of the start of a raw string of Rust, such as `br#"`.
fn raw_start(text: &str) -> Option<usize> {
    let after = text.strip_prefix('b').unwrap_or(text);
    let after = after.strip_prefix('c').unwrap_or(after).strip_prefix('r')?;
    let quote = after.trim_start_matches('#').strip_prefix('"')?;
    Some(text.len() - quote.len())
}

/// Length of a number, with parts such as `0xff_u8` and `1.5e-3`.
fn number(text: &str) -> usize {
    let mut previous = '0';
    let is_hex = text.starts_with("0x") || text.starts_with("0X");
    let mut signs = text.char_indices().peekable();
    while let Some((byte, sign)) = signs.next() {
        let next = signs.peek().map(|(_, next)| *next);
        let has_digit = next.is_some_and(|next| next.is_ascii_digit());
        let belongs = is_letter(sign)
            || sign.is_ascii_digit()
            || sign == '.' && has_digit
            || matches!(sign, '+' | '-') && matches!(previous, 'e' | 'E') && has_digit && !is_hex;
        if !belongs {
            return byte;
        }
        previous = sign;
    }
    text.len()
}

fn is_letter(sign: char) -> bool {
    sign.is_alphabetic() || sign == '_'
}

fn word_length(text: &str) -> usize {
    let end = text.find(|sign: char| !is_letter(sign) && !sign.is_numeric());
    end.unwrap_or(text.len())
}

/// Like [`word_length`], for the names of tags and attributes.
fn tag_length(text: &str) -> usize {
    let is_part = |sign: char| is_letter(sign) || sign.is_numeric() || "-:.".contains(sign);
    text.find(|sign| !is_part(sign)).unwrap_or(text.len())
}

/// The next `char`. What belongs together on the screen does not matter here.
fn next_char(text: &str, byte: usize) -> usize {
    let next = text[byte..].chars().next();
    byte + next.map_or(0, char::len_utf8)
}

#[cfg(test)]
#[path = "lexer_tests.rs"]
mod lexer_tests;
