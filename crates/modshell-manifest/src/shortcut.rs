use std::fmt;

use serde::Deserialize;
use thiserror::Error;

/// Keys that run a command, written in the same way for all systems, such as `Mod+Shift+S`.
///
/// `Mod` is Command on macOS, and Ctrl elsewhere. It goes with a letter, with a digit, or with `Shift+` and a letter.
/// The keys `F1` to `F12` need neither of the two, but can have both. There is no Alt, since many keyboards need it to
/// type characters such as `@`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct Shortcut {
    has_mod: bool,
    has_shift: bool,
    key: String,
}

/// A shortcut that is not written as [`Shortcut`] says.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "the shortcut {0:?} must be \"Mod+\" or \"Mod+Shift+\" with a letter from A to Z, \"Mod+\" with a digit, or a key \
     from F1 to F12, which can have \"Mod+\" and \"Shift+\" too"
)]
pub struct ShortcutError(String);

impl Shortcut {
    /// Whether it needs Command on macOS, and Ctrl elsewhere.
    #[must_use]
    pub fn has_mod(&self) -> bool {
        self.has_mod
    }

    /// Whether it needs Shift.
    #[must_use]
    pub fn has_shift(&self) -> bool {
        self.has_shift
    }

    /// The other key: `A` to `Z`, `0` to `9`, or `F1` to `F12`.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    fn parse(text: &str) -> Option<Self> {
        let after_mod = text.strip_prefix("Mod+");
        let rest = after_mod.unwrap_or(text);
        let after_shift = rest.strip_prefix("Shift+");
        let key = after_shift.unwrap_or(rest);
        let (has_mod, has_shift) = (after_mod.is_some(), after_shift.is_some());
        let is_possible = match key.as_bytes() {
            [b'A'..=b'Z'] => has_mod,
            // With Shift, they are other characters, and which ones depends on the keyboard.
            [b'0'..=b'9'] => has_mod && !has_shift,
            [b'F', b'1'..=b'9'] | [b'F', b'1', b'0'..=b'2'] => true,
            _ => false,
        };
        is_possible.then(|| Self {
            has_mod,
            has_shift,
            key: key.to_owned(),
        })
    }
}

impl TryFrom<String> for Shortcut {
    type Error = ShortcutError;

    fn try_from(text: String) -> Result<Self, ShortcutError> {
        Self::parse(&text).ok_or(ShortcutError(text))
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifier = if self.has_mod { "Mod+" } else { "" };
        let shift = if self.has_shift { "Shift+" } else { "" };
        write!(f, "{modifier}{shift}{}", self.key)
    }
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod shortcut_tests;
