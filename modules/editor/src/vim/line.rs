//! What is typed after `:`.

/// A command that is about the whole text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LineCommand {
    Save,
    /// Closes the tab. The user is asked about changes.
    Close,
    SaveAndClose,
    /// Closes the tab, and the changes are lost.
    Discard,
    /// Goes to a line, from 1.
    GoTo(usize),
    LastLine,
}

/// Reads a command without its `:`. `None` if there is none with this name.
pub(super) fn parse(line: &str) -> Option<LineCommand> {
    let command = match line.trim() {
        "w" | "write" | "w!" => LineCommand::Save,
        "q" | "quit" | "clo" | "close" => LineCommand::Close,
        "wq" | "wq!" | "x" | "x!" | "xit" => LineCommand::SaveAndClose,
        "q!" | "quit!" => LineCommand::Discard,
        "$" => LineCommand::LastLine,
        number => LineCommand::GoTo(number.parse().ok()?),
    };
    Some(command)
}

#[cfg(test)]
#[path = "line_tests.rs"]
mod line_tests;
