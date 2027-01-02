//! What is open in a panel.

use std::path::{Path, PathBuf};

use panework::egui::{Align, FontId, Layout, Panel, RichText, Ui};

use crate::buffer::Pos;
use crate::file::{self, Format, Loaded, Stamp};
use crate::text::{Indent, Text};
use crate::view::View;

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
    format: Format,
    /// How the file was when it was read or written. `None` if there was none.
    stamp: Option<Stamp>,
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
            format: loaded.format,
            stamp: Some(loaded.stamp),
        })
    }
}

impl Document {
    /// A new text.
    pub(crate) fn empty(indent: Indent) -> Self {
        let open = Open {
            text: Text::new("", indent),
            view: View::default(),
            format: Format::default(),
            stamp: None,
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

    /// Writes the text into its file, or into another one, to which it belongs then. The error is for the user.
    pub(crate) fn save(&mut self, path: &Path) -> Result<(), String> {
        let open = self.open_mut();
        let open = open.ok_or("the file was not read, so there is nothing to save")?;
        let text = open.text.buffer().text();
        open.stamp = Some(file::write(path, &text, open.format)?);
        open.text.set_saved();
        self.path = Some(path.to_owned());
        Ok(())
    }

    /// The whole panel.
    pub(crate) fn show(&mut self, ui: &mut Ui, font: &FontId, indent: Indent) {
        if let (Some(path), Content::Waiting(cursor)) = (&self.path, &self.content) {
            self.content = match file::read(path) {
                Ok(loaded) => Content::Open(Open::new(loaded, *cursor, indent)),
                Err(reason) => Content::Failed(reason, *cursor),
            };
        }
        match &mut self.content {
            Content::Open(open) => {
                let path = self.path.as_deref();
                Panel::bottom("place").show(ui, |ui| place(ui, path, open));
                open.text.set_indent_width(indent.width);
                open.view.show(ui, &mut open.text, font);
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

/// The line below the text: where the cursor is, and which file this is.
fn place(ui: &mut Ui, path: Option<&Path>, open: &Open) {
    let text = &open.text;
    let (line, column) = (text.cursor().line + 1, text.column_of(text.cursor()) + 1);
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
            let path = RichText::new(path).weak();
            ui.add(panework::egui::Label::new(path).truncate());
        });
    });
}
