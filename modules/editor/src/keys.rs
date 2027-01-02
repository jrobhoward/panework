//! What the keys do in a text.

use panework::egui::{Key, Modifiers};

use crate::text::{Step, Text};

/// Where a key leads. `page` is how many lines can be seen.
pub(crate) fn step(key: Key, modifiers: Modifiers, page: usize) -> Option<Step> {
    // Alt on macOS, and Ctrl elsewhere. The text fields of egui take both everywhere.
    let by_words = modifiers.alt || modifiers.ctrl;
    let step = match key {
        Key::ArrowLeft if by_words => Step::WordLeft,
        Key::ArrowLeft if modifiers.mac_cmd => Step::LineStart,
        Key::ArrowLeft => Step::Left,
        Key::ArrowRight if by_words => Step::WordRight,
        Key::ArrowRight if modifiers.mac_cmd => Step::LineEnd,
        Key::ArrowRight => Step::Right,
        Key::ArrowUp if modifiers.command => Step::Start,
        Key::ArrowUp => Step::Up(1),
        Key::ArrowDown if modifiers.command => Step::End,
        Key::ArrowDown => Step::Down(1),
        // One line stays, so that it is clear how the text goes on.
        Key::PageUp => Step::Up(page.saturating_sub(1).max(1)),
        Key::PageDown => Step::Down(page.saturating_sub(1).max(1)),
        Key::Home if modifiers.command => Step::Start,
        Key::Home => Step::LineStart,
        Key::End if modifiers.command => Step::End,
        Key::End => Step::LineEnd,
        _ => return None,
    };
    Some(step)
}

/// Does what a key stands for, unless it only types a character. Returns whether it stands for something.
pub(crate) fn press(text: &mut Text, key: Key, modifiers: Modifiers, page: usize) -> bool {
    if let Some(step) = step(key, modifiers, page) {
        text.go(step, modifiers.shift);
        return true;
    }
    let by_words = modifiers.alt || modifiers.ctrl;
    match key {
        Key::Backspace if by_words => text.delete(Step::WordLeft),
        Key::Backspace if modifiers.mac_cmd => text.delete(Step::LineStart),
        Key::Backspace => text.backspace(),
        Key::Delete if by_words => text.delete(Step::WordRight),
        Key::Delete => text.delete(Step::Right),
        Key::A if modifiers.command => text.select_all(),
        // These keys are for other things together with Ctrl.
        _ if modifiers.command || modifiers.ctrl || modifiers.alt => return false,
        Key::Enter => text.new_line(),
        Key::Tab if modifiers.shift => text.unindent(),
        Key::Tab => text.indent(),
        Key::Escape => text.set_cursor(text.cursor()),
        _ => return false,
    }
    true
}
