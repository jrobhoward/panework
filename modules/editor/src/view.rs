//! The part of a panel that shows the text, with line numbers. Only the lines that can be seen are laid out, so it does
//! not matter how long the text is.

use std::mem;
use std::ops::Range;
use std::sync::Arc;

use panework::egui::text::{LayoutJob, TextFormat};
use panework::egui::text_selection::visuals::paint_text_cursor;
use panework::egui::{
    Align2, Color32, CursorIcon, Event, EventFilter, FontId, Galley, IMEPurpose, Id, ImeEvent, Key,
    Modifiers, Painter, Pos2, Rect, Response, Role, ScrollArea, Sense, StrokeKind, Ui, UiBuilder,
    Vec2, WidgetInfo, output, pos2, vec2,
};

use crate::buffer::Pos;
use crate::columns::{self, Cell};
use crate::keys;
use crate::search::Search;
use crate::syntax::{self, Part, Syntax, Token};
use crate::text::{Step, Text};
use crate::vim::{self, Register, Vim, Wish};

/// Columns beside the cursor that can be seen too, if there is room.
const MARGIN: usize = 4;
/// Longest line in which matches of a search are marked, in bytes. In others, it would take too long.
const MAX_MARKED: usize = 10_000;
/// Most columns of a line that are drawn. No screen is wider.
const MAX_COLUMNS: usize = 2_000;

/// How a text is shown. What is in the text belongs to [`Text`].
#[derive(Debug, Default)]
pub(crate) struct View {
    /// How far it is scrolled, in points.
    offset: Vec2,
    /// Whether the offset was changed here. Otherwise the scroll area does that, for example after a swipe.
    is_moved: bool,
    /// Size of the part that can be seen, in points.
    size: Vec2,
    /// Columns of the longest line that was seen.
    widest: usize,
    /// Whether the cursor has to be in sight.
    reveals: bool,
    wants_focus: bool,
    /// What an input method is writing. It is not in the text yet.
    composed: String,
    /// When the cursor moved last. It does not blink at once then.
    moved_at: f64,
    /// The line where the user has begun to select whole lines, at the line numbers.
    selects_lines: Option<usize>,
    /// What the keys want for the whole document.
    wish: Option<Wish>,
}

/// What the text looks like in a frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Look<'a> {
    pub(crate) font: &'a FontId,
    /// What is marked.
    pub(crate) marked: Option<&'a Search>,
}

/// What the keys do.
#[derive(Debug)]
pub(crate) enum Keys<'a> {
    Usual,
    Vim(&'a mut Vim, &'a mut Register),
}

impl Keys<'_> {
    fn type_text(&mut self, text: &mut Text, typed: &str) -> Option<Wish> {
        match self {
            Self::Usual => {
                text.type_text(typed);
                None
            }
            Self::Vim(vim, register) => vim.type_text(text, register, typed),
        }
    }

    fn press(
        &mut self,
        text: &mut Text,
        key: Key,
        modifiers: Modifiers,
        page: usize,
    ) -> Option<Wish> {
        match self {
            Self::Usual => {
                keys::press(text, key, modifiers, page);
                None
            }
            Self::Vim(vim, register) => vim.press(text, register, key, modifiers, page),
        }
    }

    fn paste(&mut self, text: &mut Text, pasted: &str) {
        match self {
            Self::Usual => text.insert(pasted),
            Self::Vim(vim, _) => vim.paste(text, pasted),
        }
    }

    /// What is marked because of the keys.
    fn marked(&self) -> Option<&Search> {
        match self {
            Self::Usual => None,
            Self::Vim(vim, _) => vim.marked(),
        }
    }

    /// Where the cursor is for the user. With a selection, that of the text can be behind it.
    fn cursor(&self, text: &Text) -> Pos {
        match self {
            Self::Usual => text.cursor(),
            Self::Vim(vim, _) => vim.cursor(text),
        }
    }

    /// The character that the cursor is on, unless it is between two of them.
    fn block(&self, text: &Text) -> Option<Pos> {
        match self {
            Self::Usual => None,
            Self::Vim(vim, _) => vim.block(text),
        }
    }
}

/// How the text is drawn in a frame.
#[derive(Debug, Clone, Copy)]
struct Style<'a> {
    look: Look<'a>,
    grid: Grid,
    /// The character that the cursor is on, unless it is between two of them.
    block: Option<Pos>,
}

/// How large a character is, in points.
#[derive(Debug, Clone, Copy)]
struct Grid {
    width: f32,
    height: f32,
}

impl Grid {
    fn new(ui: &Ui, font: &FontId) -> Self {
        // A single character could be rounded.
        let sample = "m".repeat(100);
        let galley = ui
            .painter()
            .layout_no_wrap(sample, font.clone(), Color32::WHITE);
        Self {
            width: (galley.size().x / 100.0).max(1.0),
            height: ui.fonts_mut(|fonts| fonts.row_height(font)).max(1.0),
        }
    }

    fn x(self, column: usize) -> f32 {
        column as f32 * self.width
    }

    fn y(self, line: usize) -> f32 {
        line as f32 * self.height
    }

    /// The line and column at a place, and how far it is into the column, from 0 to 1.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`as` stops at the limits"
    )]
    fn at(self, place: Vec2) -> (usize, usize, f32) {
        let column = (place.x / self.width).max(0.0);
        let line = (place.y / self.height).max(0.0);
        (line as usize, column as usize, column.fract())
    }
}

/// What is needed to paint the text in a frame.
struct Page<'a> {
    /// Paints only in the part that can be seen.
    painter: Painter,
    /// Where the text begins, which can be far outside.
    origin: Pos2,
    font: &'a FontId,
    grid: Grid,
    has_focus: bool,
}

impl Page<'_> {
    /// The corner at the top left of a character.
    fn place(&self, line: usize, column: usize) -> Pos2 {
        self.origin + vec2(self.grid.x(column), self.grid.y(line))
    }

    fn layout(&self, text: &str, color: Color32) -> Arc<Galley> {
        layout(&self.painter, [(text, color)], self.font)
    }

    fn pieces(&self, ui: &Ui, piece: &Piece, usual: Color32) -> Arc<Galley> {
        let mut start = 0;
        let parts = piece.parts.iter().map(|(end, token)| {
            let text = &piece.text[start..*end];
            start = *end;
            let color = token.map_or(usual, |token| token.color(ui.visuals()));
            (text, color)
        });
        layout(&self.painter, parts, self.font)
    }
}

impl View {
    /// Takes the keyboard when it is drawn next.
    pub(crate) fn focus(&mut self) {
        self.wants_focus = true;
    }

    /// Scrolls to the cursor when it is drawn next.
    pub(crate) fn reveal(&mut self) {
        self.reveals = true;
    }

    /// Fills the rest of `ui` with the text, and does what the user wants of it.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        text: &mut Text,
        look: Look<'_>,
        mut keys: Keys<'_>,
        syntax: &mut Syntax,
    ) {
        let font = look.font;
        let grid = Grid::new(ui, font);
        let area = ui.available_rect_before_wrap();
        let id = ui.make_persistent_id("text");
        if let Keys::Vim(vim, _) = &mut keys {
            vim.follow(text);
        }
        let before = (keys.cursor(text), text.buffer().version());
        let has_focus = ui.memory(|memory| memory.has_focus(id));
        if has_focus {
            self.keyboard(ui, id, text, grid, &mut keys);
        }
        let block = keys.block(text);
        let look = Look {
            marked: look.marked.or(keys.marked()),
            ..look
        };
        let style = Style { look, grid, block };

        let last = text.buffer().last_line() + 1;
        // One column on each side.
        let digits = last.to_string().len().max(3) + 2;
        let numbers = area.with_max_x((area.left() + grid.x(digits)).min(area.right()));
        let place = area.with_min_x(numbers.right());
        ui.painter()
            .rect_filled(area, 0.0, ui.visuals().text_edit_bg_color());
        let cursor = keys.cursor(text);
        if (cursor, text.buffer().version()) != before {
            self.reveal();
        }
        if self.reveals {
            self.scroll_to(text, cursor, grid, place.size());
        }
        let mut inner = ui.new_child(UiBuilder::new().max_rect(place).id_salt("area"));
        inner.set_clip_rect(place.intersect(ui.clip_rect()));
        let mut scroll = ScrollArea::both().auto_shrink(false);
        if mem::take(&mut self.is_moved) {
            scroll = scroll.scroll_offset(self.offset);
        }
        let output = scroll.show_viewport(&mut inner, |ui, visible| {
            let response = self.contents(ui, visible, id, text, style, syntax);
            (response, place.min - ui.max_rect().min)
        });
        let (response, painted) = output.inner;
        self.size = output.inner_rect.size();
        self.offset = output.state.unclamped_offset();
        // Scrolling counts from the next frame on. Until then, the numbers belong to what was painted.
        self.line_numbers(ui, numbers, painted, text, cursor.line, style);
        ui.advance_cursor_after_rect(area);

        if self.wants_focus {
            self.wants_focus = false;
            response.request_focus();
        }
        if (keys.cursor(text), text.buffer().version()) != before {
            self.moved_at = ui.input(|input| input.time);
            ui.ctx().request_repaint();
        }
    }

    /// Lines that can be seen completely.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`as` stops at the limits"
    )]
    fn page(&self, grid: Grid) -> usize {
        ((self.size.y / grid.height) as usize).max(1)
    }

    /// Changes the offset so that the cursor can be seen. `size` counts if nothing was drawn yet.
    fn scroll_to(&mut self, text: &Text, cursor: Pos, grid: Grid, size: Vec2) {
        self.reveals = false;
        let size = if self.size == Vec2::ZERO {
            size
        } else {
            self.size
        };
        let Pos { line, .. } = cursor;
        let (top, bottom) = (grid.y(line), grid.y(line + 1));
        let (first, last) = (self.offset.y, self.offset.y + size.y);
        // Far away, the lines around it matter too.
        let is_far = bottom < first - size.y / 2.0 || top > last + size.y / 2.0;
        if is_far {
            self.offset.y = (top + bottom - size.y) / 2.0;
        } else if top < first {
            self.offset.y = top;
        } else if bottom > last {
            self.offset.y = bottom - size.y;
        }
        let column = text.column_of(cursor);
        let margin = grid.x(MARGIN).min(size.x / 4.0);
        let (left, right) = (grid.x(column), grid.x(column + 1));
        if left - margin < self.offset.x {
            self.offset.x = left - margin;
        } else if right + margin > self.offset.x + size.x {
            self.offset.x = right + margin - size.x;
        }
        let end = grid.y(text.buffer().lines().len()) - size.y;
        self.offset.y = self.offset.y.min(end);
        self.offset = self.offset.max(Vec2::ZERO);
        self.is_moved = true;
    }

    /// The text itself, in the scroll area. `visible` is the part of it that can be seen.
    fn contents(
        &mut self,
        ui: &mut Ui,
        visible: Rect,
        id: Id,
        text: &mut Text,
        style: Style<'_>,
        syntax: &mut Syntax,
    ) -> Response {
        let Style { look, grid, block } = style;
        let origin = ui.max_rect().min;
        let (first, first_column, _) = grid.at(visible.min.to_vec2());
        let (last, last_column, _) = grid.at(visible.max.to_vec2());
        let columns = first_column..last_column.min(first_column + MAX_COLUMNS) + 1;
        for line in text.buffer().lines().iter().take(last + 1).skip(first) {
            let width = columns::column_of(line, line.len(), text.tab());
            self.widest = self.widest.max(width);
        }
        // Another program can have made the text shorter meanwhile.
        let lines = grid.y(text.buffer().lines().len());
        // Room for the cursor at the end of the line.
        let size = vec2(grid.x(self.widest + MARGIN + 1), lines).max(visible.size());
        ui.advance_cursor_after_rect(Rect::from_min_size(origin, size));

        let seen = visible.translate(origin.to_vec2());
        // With a finger, the same movement scrolls.
        let is_touched = ui.input(|input| input.any_touches());
        let sense = if is_touched {
            Sense::click()
        } else {
            Sense::click_and_drag()
        };
        let response = ui.interact(seen, id, sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Document, true, "Text"));
        self.pointer(ui, &response, origin, text, style);

        let page = Page {
            painter: ui.painter_at(seen),
            origin,
            font: look.font,
            grid,
            has_focus: response.has_focus(),
        };
        let end = (last + 1).min(text.buffer().lines().len());
        Self::selection(ui, &page, text, first..end);
        let color = syntax::usual(ui.visuals());
        syntax.follow(text);
        if !syntax.reach(text.buffer(), end.saturating_sub(1)) {
            // The colours come a little later. Until then, the text is there without them.
            ui.ctx().request_repaint();
        }
        for line in first..end {
            if let Some(search) = look.marked {
                Self::marks(ui, &page, text, line, search);
            }
            let parts = syntax.parts(text.buffer(), line);
            let content = text.buffer().line(line);
            for piece in pieces(content, text.tab(), columns.clone(), &parts) {
                let galley = page.pieces(ui, &piece, color);
                page.painter
                    .galley(page.place(line, piece.column), galley, color);
            }
        }
        if page.has_focus {
            match block {
                Some(pos) => Self::block(ui, &page, text, pos),
                None => self.cursor(ui, &page, text),
            }
        }
        response
    }

    /// Selects with the mouse, or with a finger.
    fn pointer(
        &mut self,
        ui: &Ui,
        response: &Response,
        origin: Pos2,
        text: &mut Text,
        style: Style<'_>,
    ) {
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        let (line, column, within) = style.grid.at(pointer - origin);
        // The closest place between two characters.
        let closest = if within > 0.5 { column + 1 } else { column };
        let place = text.at_column(line, closest);
        let extends = ui.input(|input| input.modifiers.shift);
        let (pressed, down) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.primary_pressed(), pointer.primary_down())
        });
        let is_drag = response.sense.senses_drag();
        if response.triple_clicked() {
            let range = text.line_at(line.min(text.buffer().last_line()));
            text.select(range.start, range.end);
        } else if response.double_clicked() {
            // Not the closest place, but the character under the pointer.
            let range = text.word_at(text.at_column(line, column));
            text.select(range.start, range.end);
        } else if (is_drag && pressed || !is_drag && response.clicked()) && !extends {
            let is_block = style.block.is_some();
            text.set_cursor(if is_block {
                text.at_column(line, column)
            } else {
                place
            });
        } else if is_drag && down && (response.dragged() || pressed) && text.cursor() != place {
            text.extend_to(place);
            self.reveal();
        } else if response.clicked() && extends {
            text.extend_to(place);
        }
        if response.secondary_clicked() {
            let selection = text.selection();
            if !(selection.start..=selection.end).contains(&place) {
                text.set_cursor(place);
            }
        }
        if response.is_pointer_button_down_on() || response.clicked() {
            response.request_focus();
            self.composed.clear();
        }
        if response.dragged() && !response.rect.contains(pointer) {
            // The text goes on scrolling while the pointer stays where it is.
            ui.ctx().request_repaint();
        }
    }

    fn selection(ui: &Ui, page: &Page<'_>, text: &Text, lines: Range<usize>) {
        let Range { start, end } = text.selection();
        let (painter, grid) = (&page.painter, page.grid);
        if start == end {
            if page.has_focus && lines.contains(&start.line) {
                let top = page.place(start.line, 0).y;
                let row = painter.clip_rect().with_min_y(top);
                let row = row.with_max_y(top + grid.height);
                painter.rect_filled(row, 0.0, ui.visuals().faint_bg_color);
            }
            return;
        }
        for line in lines.start.max(start.line)..lines.end.min(end.line + 1) {
            let from = if line == start.line {
                text.column_of(start)
            } else {
                0
            };
            let to = if line == end.line {
                text.column_of(end)
            } else {
                // The end of the line is selected too.
                text.column_of(text.buffer().end_of_line(line)) + 1
            };
            let bottom = page.place(line, to) + vec2(0.0, grid.height);
            let rect = Rect::from_min_max(page.place(line, from), bottom);
            painter.rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
        }
    }

    /// What a search finds in a line.
    fn marks(ui: &Ui, page: &Page<'_>, text: &Text, line: usize, search: &Search) {
        let content = text.buffer().line(line);
        if content.len() > MAX_MARKED {
            return;
        }
        let stroke = (1.0, ui.visuals().warn_fg_color);
        for found in search.in_line(content) {
            let ends = [found.start, found.end];
            let [from, to] = ends.map(|byte| text.column_of(Pos::new(line, byte)));
            let bottom = page.place(line, to) + vec2(0.0, page.grid.height);
            let rect = Rect::from_min_max(page.place(line, from), bottom);
            page.painter
                .rect_stroke(rect, 2.0, stroke, StrokeKind::Inside);
        }
    }

    /// The cursor on a character. An input method would only be in the way of commands, so there is none.
    fn block(ui: &Ui, page: &Page<'_>, text: &Text, pos: Pos) {
        let (column, tab) = (text.column_of(pos), text.tab());
        let line = text.buffer().line(pos.line);
        let cell = columns::cells_in(line, tab, column..column + 1).next();
        // Of a tab, only the first column.
        let cell = cell.filter(|cell| cell.text != "\t");
        let size = vec2(
            page.grid.x(cell.map_or(1, |cell| cell.width)),
            page.grid.height,
        );
        let place = page.place(pos.line, column);
        let visuals = ui.visuals();
        let rect = Rect::from_min_size(place, size);
        page.painter
            .rect_filled(rect, 0.0, visuals.text_cursor.stroke.color);
        if let Some(cell) = cell {
            let color = visuals.text_edit_bg_color();
            let galley = page.layout(cell.text, color);
            page.painter.galley(place, galley, color);
        }
    }

    /// The cursor, and before it what an input method is writing.
    fn cursor(&self, ui: &Ui, page: &Page<'_>, text: &Text) {
        let (painter, grid) = (&page.painter, page.grid);
        let cursor = text.cursor();
        let mut place = page.place(cursor.line, text.column_of(cursor));
        if !self.composed.is_empty() {
            let visuals = ui.visuals();
            let color = visuals.strong_text_color();
            let galley = page.layout(&self.composed, color);
            let area = Rect::from_min_size(place, vec2(galley.size().x, grid.height));
            // Over what comes after the cursor. The text does not change before it is done.
            painter.rect_filled(area, 0.0, visuals.text_edit_bg_color());
            painter.hline(area.x_range(), area.bottom() - 1.0, (1.0, color));
            painter.galley(place, galley, color);
            place.x = area.right();
        }
        let rect = Rect::from_min_size(place, vec2(0.0, grid.height));
        let (now, is_window_used) = ui.input(|input| (input.time, input.focused));
        if is_window_used {
            paint_text_cursor(ui, painter, rect, now - self.moved_at);
        }
        ui.output_mut(|output| {
            output.ime = Some(output::IMEOutput {
                purpose: IMEPurpose::Normal,
                rect: painter.clip_rect(),
                cursor_rect: rect,
                should_interrupt_composition: false,
            });
        });
    }

    /// The numbers beside the text, which was painted with this offset. A click on one selects the line.
    fn line_numbers(
        &mut self,
        ui: &Ui,
        area: Rect,
        offset: Vec2,
        text: &mut Text,
        current: usize,
        style: Style<'_>,
    ) {
        let Style { look, grid, .. } = style;
        let painter = ui.painter_at(area.with_max_y(area.top() + self.size.y));
        let (first, _, _) = grid.at(offset);
        let (last, _, _) = grid.at(offset + self.size);
        let top = area.top() - offset.y;
        for line in first..(last + 1).min(text.buffer().lines().len()) {
            let color = if line == current {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            let place = pos2(area.right() - grid.width, top + grid.y(line));
            let number = (line + 1).to_string();
            painter.text(place, Align2::RIGHT_TOP, number, look.font.clone(), color);
        }
        let id = ui.make_persistent_id("numbers");
        let response = ui.interact(area, id, Sense::click_and_drag());
        let is_down = ui.input(|input| input.pointer.primary_down());
        let pointer = response.interact_pointer_pos().filter(|_| is_down);
        let Some(pointer) = pointer else {
            self.selects_lines = None;
            return;
        };
        let (line, _, _) = grid.at(pos2(0.0, pointer.y) - pos2(0.0, top));
        let line = line.min(text.buffer().last_line());
        let first = *self.selects_lines.get_or_insert(line);
        let (first, line) = (text.line_at(first), text.line_at(line));
        let (anchor, cursor) = if line.start < first.start {
            (first.end, line.start)
        } else {
            (first.start, line.end)
        };
        if text.cursor() != cursor || text.selection().is_empty() {
            text.select(anchor, cursor);
            self.reveal();
            self.wants_focus = true;
        }
    }

    /// Does what the user types.
    fn keyboard(&mut self, ui: &Ui, id: Id, text: &mut Text, grid: Grid, keys: &mut Keys<'_>) {
        let filter = EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        let events = ui.input(|input| input.filtered_events(&filter));
        let page = self.page(grid);
        for event in events {
            match event {
                Event::Copy if !text.selection().is_empty() => ui.copy_text(text.selected_text()),
                Event::Cut if !text.selection().is_empty() => {
                    ui.copy_text(text.selected_text());
                    text.insert("");
                }
                // Other programs can bring the line ends of Windows.
                Event::Paste(pasted) => keys.paste(text, &pasted.replace("\r\n", "\n")),
                // The key Enter comes as a key.
                Event::Text(typed) if !matches!(typed.as_str(), "" | "\n" | "\r") => {
                    let wish = keys.type_text(text, &typed);
                    self.grant(ui, wish);
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let step = if keys.block(text).is_some() {
                        vim::page_step(key, modifiers, page)
                    } else if let Key::PageUp | Key::PageDown = key {
                        keys::step(key, modifiers, page)
                    } else {
                        None
                    };
                    if let Some(step) = step {
                        self.turn_page(text, grid, step);
                    }
                    let wish = keys.press(text, key, modifiers, page);
                    self.grant(ui, wish);
                }
                Event::Ime(event) => self.compose(ui, text, event, keys),
                _ => {}
            }
        }
    }

    fn grant(&mut self, ui: &Ui, wish: Option<Wish>) {
        match wish {
            Some(Wish::Copy(text)) => ui.copy_text(text),
            Some(wish) => self.wish = Some(wish),
            None => {}
        }
    }

    /// What the keys want for the whole document, once.
    pub(crate) fn take_wish(&mut self) -> Option<Wish> {
        self.wish.take()
    }

    /// Scrolls by as many lines as the cursor is about to move.
    fn turn_page(&mut self, text: &Text, grid: Grid, step: Step) {
        let y = match step {
            Step::Up(lines) => self.offset.y - grid.y(lines),
            Step::Down(lines) => self.offset.y + grid.y(lines),
            _ => return,
        };
        let bottom = grid.y(text.buffer().lines().len()) - self.size.y;
        self.offset.y = y.min(bottom).max(0.0);
        self.is_moved = true;
    }

    /// Follows an input method, as for Japanese.
    fn compose(&mut self, ui: &Ui, text: &mut Text, event: ImeEvent, keys: &mut Keys<'_>) {
        match event {
            ImeEvent::Preedit { text: composed, .. } => self.composed = composed,
            ImeEvent::Commit(typed) => {
                self.composed.clear();
                if !matches!(typed.as_str(), "" | "\n" | "\r") {
                    let wish = keys.type_text(text, &typed);
                    self.grant(ui, wish);
                }
            }
            ImeEvent::DeleteSurrounding {
                before_chars,
                after_chars,
            } => text.delete_around(before_chars, after_chars),
            _ => {}
        }
    }
}

/// A part of a line that is drawn at once.
#[derive(Debug, PartialEq, Eq)]
struct Piece {
    column: usize,
    text: String,
    /// Where each part with a colour ends in `text`. The last one ends with it.
    parts: Vec<(usize, Option<Token>)>,
}

/// The parts of a line in some columns. A tab ends a part. Characters with two columns have one of their own, since the
/// font can have another width for them.
fn pieces(line: &str, tab: usize, columns: Range<usize>, parts: &[Part]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut end = None;
    let mut parts = parts.iter().peekable();
    for cell in columns::cells_in(line, tab, columns) {
        let Cell {
            text,
            byte,
            column,
            width,
        } = cell;
        while parts.next_if(|(range, _)| range.end <= byte).is_some() {}
        let part = parts.peek().filter(|(range, _)| range.contains(&byte));
        let token = part.map(|(_, token)| *token);
        if text == "\t" {
            end = None;
            continue;
        }
        // A sign for what has no picture, such as the end of a line on Windows.
        let text = if text.chars().all(char::is_control) {
            "·"
        } else {
            text
        };
        match pieces.last_mut() {
            Some(piece) if width == 1 && end == Some(column) => {
                piece.text.push_str(text);
                let end = piece.text.len();
                match piece.parts.last_mut() {
                    Some(last) if last.1 == token => last.0 = end,
                    _ => piece.parts.push((end, token)),
                }
            }
            _ => pieces.push(Piece {
                column,
                text: text.to_owned(),
                parts: vec![(text.len(), token)],
            }),
        }
        end = (width == 1).then_some(column + width);
    }
    pieces
}

/// Texts after each other, each with a colour.
fn layout<'a>(
    painter: &Painter,
    texts: impl IntoIterator<Item = (&'a str, Color32)>,
    font: &FontId,
) -> Arc<Galley> {
    let mut job = LayoutJob {
        break_on_newline: false,
        ..LayoutJob::default()
    };
    for (text, color) in texts {
        job.append(text, 0.0, TextFormat::simple(font.clone(), color));
    }
    painter.layout_job(job)
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod view_tests;
