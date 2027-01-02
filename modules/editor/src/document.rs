//! What is open in a panel.

use std::path::{Path, PathBuf};

use panework::egui::{Align, Layout, Panel, RichText, Ui};

use crate::buffer::Pos;
use crate::file::{self, Format, Loaded, Stamp};
use crate::find::{Find, Found};
use crate::settings::Settings;
use crate::syntax::Syntax;
use crate::text::{Indent, Text};
use crate::view::{Keys, Look, View};
use crate::vim::{Register, Vim, Wish};

/// A text with the file that it belongs to.
#[derive(Debug)]
pub(crate) struct Document {
    /// `None` for a text that was never saved.
    path: Option<PathBuf>,
    content: Content,
}

#[derive(Debug)]
enum Content {
    /// The file is read when the panel is drawn for the first time. There can be many after a start.
    Waiting(Pos),
    Open(Box<Open>),
    /// Why the file could not be read.
    Failed(String, Pos),
}

#[derive(Debug)]
struct Open {
    text: Text,
    view: View,
    find: Find,
    /// The keys of Vim, if the user wants them.
    vim: Option<Vim>,
    syntax: Syntax,
    format: Format,
    /// How the file was when it was read or written. `None` if there was none.
    stamp: Option<Stamp>,
    /// How it was when it was looked at last. The same, unless there is a [`Notice`].
    seen: Option<Stamp>,
    notice: Option<Notice>,
}

/// What another program did to the file, while the text here has changes.
#[derive(Debug, PartialEq, Eq)]
enum Notice {
    Changed,
    /// Why the changed file could not be read.
    Unreadable(String),
    /// The file is not there any more.
    Gone {
        /// The version of the text if all of it was in the file. That can come back.
        saved: Option<u64>,
    },
}

impl Open {
    fn new(loaded: Loaded, cursor: Pos, indent: Indent) -> Box<Self> {
        let mut text = Text::new(&loaded.text, indent);
        text.set_cursor(cursor);
        let mut view = View::default();
        view.reveal();
        Box::new(Self {
            text,
            view,
            find: Find::default(),
            vim: None,
            syntax: Syntax::default(),
            format: loaded.format,
            stamp: Some(loaded.stamp),
            seen: Some(loaded.stamp),
            notice: None,
        })
    }

    /// Follows the options.
    fn choose_keys(&mut self, has_vim: bool) {
        if !has_vim {
            if let Some(mut vim) = self.vim.take() {
                vim.leave(&mut self.text);
            }
        } else if self.vim.is_none() {
            self.vim = Some(Vim::new(&mut self.text));
        }
    }
}

impl Document {
    /// A new text.
    pub(crate) fn empty(indent: Indent) -> Self {
        let open = Open {
            text: Text::new("", indent),
            view: View::default(),
            find: Find::default(),
            vim: None,
            syntax: Syntax::default(),
            format: Format::default(),
            stamp: None,
            seen: None,
            notice: None,
        };
        Self {
            path: None,
            content: Content::Open(Box::new(open)),
        }
    }

    /// The text of a file. The error is for the user.
    pub(crate) fn read(path: &Path, indent: Indent) -> Result<Self, String> {
        let open = Open::new(file::read(path)?, Pos::START, indent);
        Ok(Self {
            path: Some(path.to_owned()),
            content: Content::Open(open),
        })
    }

    /// The text of a file that was open when the program ended.
    pub(crate) fn restored(path: PathBuf, cursor: Pos) -> Self {
        Self {
            path: Some(path),
            content: Content::Waiting(cursor),
        }
    }

    fn open(&self) -> Option<&Open> {
        match &self.content {
            Content::Open(open) => Some(open),
            _ => None,
        }
    }

    fn open_mut(&mut self) -> Option<&mut Open> {
        match &mut self.content {
            Content::Open(open) => Some(open),
            _ => None,
        }
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(crate) fn cursor(&self) -> Pos {
        match &self.content {
            Content::Open(open) => open.text.cursor(),
            Content::Waiting(cursor) | Content::Failed(_, cursor) => *cursor,
        }
    }

    pub(crate) fn text(&self) -> Option<&Text> {
        self.open().map(|open| &open.text)
    }

    /// The shortcuts of the shell that are keys of the text now.
    pub(crate) fn shortcuts(&self) -> &'static [&'static str] {
        let vim = self.open().and_then(|open| open.vim.as_ref());
        vim.map_or(&[], Vim::shortcuts)
    }

    pub(crate) fn is_modified(&self) -> bool {
        let text = self.text();
        text.is_some_and(|text| text.buffer().is_modified())
    }

    /// Whether another program has changed the file since it was read or written here. Deleting it does not count, since
    /// nothing can be lost then.
    pub(crate) fn has_conflict(&self) -> bool {
        let now = self.path.as_deref().and_then(Stamp::of);
        let known = self.open().and_then(|open| open.stamp);
        now.is_some() && known.is_some() && now != known
    }

    /// The file, and how it was when it was looked at last. `None` if no file was read.
    pub(crate) fn watched(&self) -> Option<(PathBuf, Option<Stamp>)> {
        Some((self.path.clone()?, self.open()?.seen))
    }

    /// Looks whether another program has changed the file. Takes over the new text if there are no changes here.
    /// Returns whether it did that.
    pub(crate) fn look(&mut self) -> bool {
        let Some(path) = self.path.clone() else {
            return false;
        };
        let now = Stamp::of(&path);
        let Some(open) = self.open_mut().filter(|open| open.seen != now) else {
            return false;
        };
        open.seen = now;
        let buffer = open.text.buffer();
        if now.is_none() {
            let saved = (!buffer.is_modified()).then_some(buffer.version());
            open.notice = Some(Notice::Gone { saved });
            // So that the last copy is not lost when the tab is closed.
            open.text.set_unsaved();
            return false;
        }
        let was_saved = open.notice
            == Some(Notice::Gone {
                saved: Some(buffer.version()),
            });
        if buffer.is_modified() && !was_saved {
            // It can be the same as before, after an unsaved change was taken back elsewhere.
            open.notice = (now != open.stamp).then_some(Notice::Changed);
            return false;
        }
        self.reload()
    }

    /// Takes over the text of the file. Returns whether that was possible.
    fn reload(&mut self) -> bool {
        let Some(path) = self.path.clone() else {
            return false;
        };
        let Some(open) = self.open_mut() else {
            return false;
        };
        match file::read(&path) {
            Ok(loaded) => {
                open.text.reload(&loaded.text);
                open.view.reveal();
                open.format = loaded.format;
                open.stamp = Some(loaded.stamp);
                open.seen = open.stamp;
                open.notice = None;
                true
            }
            Err(reason) => {
                open.notice = Some(Notice::Unreadable(reason));
                open.text.set_unsaved();
                false
            }
        }
    }

    /// Takes the keyboard when it is drawn next.
    pub(crate) fn focus(&mut self) {
        if let Some(open) = self.open_mut() {
            open.view.focus();
        }
    }

    /// Does something to the text, if it is there, and shows the place.
    pub(crate) fn edit(&mut self, change: impl FnOnce(&mut Text)) {
        if let Some(open) = self.open_mut() {
            change(&mut open.text);
            open.view.reveal();
            open.view.focus();
        }
    }

    /// Lets the user look for something in the text.
    pub(crate) fn find(&mut self) {
        if let Some(open) = self.open_mut() {
            open.find.open(&open.text);
        }
    }

    /// Writes the text into its file, or into another one, to which it belongs then. The error is for the user.
    pub(crate) fn save(&mut self, path: &Path) -> Result<(), String> {
        let open = self.open_mut();
        let open = open.ok_or("the file was not read, so there is nothing to save")?;
        let text = open.text.buffer().text();
        open.stamp = Some(file::write(path, &text, open.format)?);
        open.seen = open.stamp;
        open.notice = None;
        open.text.set_saved();
        self.path = Some(path.to_owned());
        Ok(())
    }

    /// What the keys want for the whole document, once.
    pub(crate) fn take_wish(&mut self) -> Option<Wish> {
        self.open_mut()?.view.take_wish()
    }

    /// Forgets all changes.
    pub(crate) fn discard(&mut self, indent: Indent) {
        *self = match &self.path {
            Some(path) => Self::restored(path.clone(), self.cursor()),
            None => Self::empty(indent),
        };
    }

    /// The whole panel.
    pub(crate) fn show(&mut self, ui: &mut Ui, settings: &Settings, register: &mut Register) {
        let indent = settings.indent();
        if let (Some(path), Content::Waiting(cursor)) = (&self.path, &self.content) {
            self.content = match file::read(path) {
                Ok(loaded) => Content::Open(Open::new(loaded, *cursor, indent)),
                Err(reason) => Content::Failed(reason, *cursor),
            };
        }
        let notice = self.open().and_then(|open| open.notice.as_ref());
        if notice.is_some_and(|notice| show_notice(ui, notice)) {
            self.reload();
        }
        match &mut self.content {
            Content::Open(open) => {
                let path = self.path.as_deref();
                Panel::bottom("place").show(ui, |ui| place(ui, path, open));
                open.text.set_indent_width(indent.width);
                open.choose_keys(settings.has_vim_keys());
                match open.find.show(ui, &mut open.text) {
                    Found::Nothing => {}
                    Found::Moved => open.view.reveal(),
                    Found::Closed => {
                        if open.vim.is_some() {
                            // Commands go on from the start of the match.
                            open.text.set_cursor(open.text.selection().start);
                        }
                        open.view.focus();
                    }
                }
                let look = Look {
                    font: &settings.font(),
                    marked: open.find.marked(),
                };
                let keys = match &mut open.vim {
                    Some(vim) => Keys::Vim(vim, register),
                    None => Keys::Usual,
                };
                open.syntax.set_path(path);
                open.view
                    .show(ui, &mut open.text, look, keys, &mut open.syntax);
            }
            Content::Failed(reason, cursor) => {
                let path = self.path.as_deref().unwrap_or(Path::new(""));
                ui.label(format!("{} was not opened: {reason}.", path.display()));
                if ui.button("Try again").clicked() {
                    self.content = Content::Waiting(*cursor);
                    ui.ctx().request_repaint();
                }
            }
            Content::Waiting(_) => {}
        }
    }
}

/// The line above the text. Returns whether the user wants to have the text of the file.
fn show_notice(ui: &mut Ui, notice: &Notice) -> bool {
    let panel = Panel::top("notice").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let text = match notice {
                Notice::Changed => "Another program has changed this file. Saving asks what to do.",
                Notice::Unreadable(reason) => &format!(
                    "Another program has changed this file, but it can't be read: {reason}."
                ),
                Notice::Gone { .. } => "This file is not there any more. Saving writes it again.",
            };
            ui.label(text);
            *notice == Notice::Changed
                && ui
                    .button("Show the new text")
                    .on_hover_text("Edit/Undo brings back yours.")
                    .clicked()
        })
    });
    panel.inner.inner
}

/// The line below the text: where the cursor is, and which file this is.
fn place(ui: &mut Ui, path: Option<&Path>, open: &Open) {
    let text = &open.text;
    let cursor = match &open.vim {
        Some(vim) => vim.cursor(text),
        None => text.cursor(),
    };
    let (line, column) = (cursor.line + 1, text.column_of(cursor) + 1);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(format!("Line {line}, column {column}"));
        if open.format.has_crlf {
            ui.weak("CRLF")
                .on_hover_text("The lines of this file end as on Windows. Saving keeps that.");
        }
        let path = path.map_or("Not saved yet".to_owned(), |path| {
            path.display().to_string()
        });
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(vim) = &open.vim {
                ui.label(vim.status());
            }
            let path = RichText::new(path).weak();
            ui.add(panework::egui::Label::new(path).truncate());
        });
    });
}
