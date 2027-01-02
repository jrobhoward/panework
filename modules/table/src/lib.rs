//! The values of the data historian as numbers.
//!
//! The panel shows the values of the chart that the user worked with last: the item of the kind `historian.view` that
//! was selected last. The values come from the service `historian.source`. The command `table.save` saves them as a CSV
//! file.
//!
//! If the chart moves on with the time, so does the table. It stays at the last row if that can be seen. Otherwise, the
//! rows that can be seen stay where they are.
#![forbid(unsafe_code)]

mod export;
mod rows;

use std::ops::Range;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use historian_data::{
    FOLLOWS, Fetch, Message, MessageError, Time, VALUES, VIEW, Values, ValuesRequest, View, follow,
    number,
};
use jiff::tz::TimeZone;
use panework::egui::style::ScrollAnimation;
use panework::egui::{Align, CentralPanel, Id, Label, Layout, Margin, Panel, RichText, Ui};
use panework::{Answer, Host, RequestId, SelectionItem, StateError, UiModule, export_module};

use egui_table::{CellInfo, Column, HeaderCellInfo, HeaderRow, PrefetchInfo, TableDelegate};
use serde::{Deserialize, Serialize};

use crate::export::Export;
use crate::rows::{Cell, Rows};

/// Rows with values of one tag, at most: more than an hour of values each second. For more, there is the file.
const MAX_ROWS: u32 = 5000;
const TIME_WIDTH: f32 = 180.0;
/// Columns can be wider if they need it, or if the user wants it.
const VALUE_WIDTH: f32 = 110.0;
const MAX_WIDTH: f32 = 600.0;
const ROW_HEIGHT: f32 = 20.0;

#[derive(Default)]
struct Table {
    /// What is shown.
    shown: Option<Shown>,
    fetch: Fetch<RequestId<Values>>,
    rows: Rows,
    /// The numbers of the rows that were drawn last, also of those of which only a part can be seen.
    drawn: Range<usize>,
    /// The row to show next, and whether it goes to the top or to the bottom.
    scroll_to: Option<(usize, Align)>,
    /// Whether to show the last row once there are values.
    wants_end: bool,
    /// Why there are no values for what is wanted now.
    problem: Option<String>,
    zone: Zone,
    export: Export,
}

/// What is shown. This is also what is saved.
#[derive(Serialize, Deserialize)]
struct Shown {
    view: View,
    /// Whether the time range moves on with the time. It ends now then.
    follows: bool,
}

impl Message for Shown {
    fn check(&self) -> Result<(), MessageError> {
        self.view.check()
    }
}

/// The time zone of the computer.
struct Zone(TimeZone);

impl Default for Zone {
    fn default() -> Self {
        Self(TimeZone::system())
    }
}

impl UiModule for Table {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, host: &Host) {
        if self.shown.is_none() {
            CentralPanel::default().show(ui, |ui| {
                ui.weak("Click on a chart to see its values here.");
            });
            return;
        }
        let top = Panel::top("about").show(ui, |ui| self.about(ui));
        let Some(Shown { view, follows }) = &mut self.shown else {
            return;
        };
        if *follows {
            let followed = follow(view.from, view.to, now(), MAX_ROWS);
            if let Some((from, to)) = followed.range {
                (view.from, view.to) = (from, to);
            }
            let wait = Duration::from_micros(followed.wait.unsigned_abs());
            ui.ctx().request_repaint_after(wait);
        }
        if top.inner {
            self.export.start(view, host);
        }
        let request = ValuesRequest {
            tags: view.tags.clone(),
            from: view.from,
            to: view.to,
            points: MAX_ROWS,
        };
        if self.fetch.needs(&request) {
            match host.request_service(VALUES, &request) {
                Ok(id) => self.fetch.asked(id, request),
                Err(error) => {
                    self.fetch.failed(request);
                    self.problem = Some(error.to_string());
                    // It is shown above, which was drawn already.
                    ui.ctx().request_repaint();
                }
            }
        }
        let frame = panework::egui::Frame::new();
        CentralPanel::default().frame(frame).show(ui, |ui| {
            let columns = self.rows.columns.iter().map(|column| {
                let width = VALUE_WIDTH..=MAX_WIDTH;
                let id = Id::unique(("table", &column.tag));
                Column::new(VALUE_WIDTH).range(width).id(id).resizable(true)
            });
            let time = Column::new(TIME_WIDTH).resizable(true);
            let columns: Vec<Column> = std::iter::once(time).chain(columns).collect();
            let mut table = egui_table::Table::new()
                .num_rows(self.rows.count() as u64)
                .columns(columns)
                .num_sticky_cols(1)
                .headers([HeaderRow::new(ROW_HEIGHT), HeaderRow::new(ROW_HEIGHT)]);
            if let Some((row, align)) = self.scroll_to.take() {
                table = table.scroll_to_row(row as u64, Some(align));
                // Nobody should see the new rows at the old place, or the way from there.
                ui.style_mut().scroll_animation = ScrollAnimation::none();
                ui.ctx().request_discard("the rows have moved");
            }
            table.show(ui, self);
        });
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        if command_id == "table.save"
            && let Some(shown) = &self.shown
        {
            self.export.start(&shown.view, host);
        }
    }

    fn answered(&mut self, answer: Answer, host: &Host) {
        let found = self.fetch.answered(|asked| answer.to(*asked));
        let Some((request, values)) = found else {
            self.export.answered(&answer, host);
            return;
        };
        let values = values.map_err(|error| error.to_string());
        let rows = values.and_then(|values| {
            let rows = Rows::new(request, values);
            rows.ok_or_else(|| "the source has sent something else".to_owned())
        });
        match rows {
            Ok(rows) => {
                self.scroll_to = self.place_in(&rows);
                self.wants_end = false;
                (self.rows, self.problem) = (rows, None);
            }
            Err(error) => {
                // The old values stay, unless they are those of another chart.
                let shown = self.rows.columns.iter().map(|column| &column.tag);
                if !shown.eq(&request.tags) {
                    self.rows = Rows::default();
                }
                self.problem = Some(error);
            }
        }
    }

    fn woken(&mut self, host: &Host) {
        self.export.woken(host);
    }

    fn service_changed(&mut self, _service: &str, _host: &Host) {
        self.fetch.restart();
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        let mut views = items.iter().filter(|item| item.kind == VIEW);
        let view = views.find_map(|item| View::decode(&item.data).ok());
        // Otherwise something else was selected, and the values stay.
        if let Some(view) = view.filter(|view| !view.tags.is_empty()) {
            let follows = items.iter().any(|item| item.kind == FOLLOWS);
            let before = self.shown.as_ref();
            let did_follow = before.is_some_and(|it| it.follows && it.view.tags == view.tags);
            self.wants_end = follows && (self.wants_end || !did_follow);
            self.shown = Some(Shown { view, follows });
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        let shown = self.shown.as_ref();
        // Can't fail for this type. An empty result would leave the old state in place.
        shown
            .and_then(|shown| shown.encode().ok())
            .unwrap_or_default()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        if state.is_empty() {
            self.shown = None;
            return Ok(());
        }
        let shown = Shown::decode(state).or_else(|_| {
            // The state from before the table could follow the time.
            let view = View::decode(state)?;
            let follows = false;
            Ok::<_, MessageError>(Shown { view, follows })
        });
        let shown = shown.map_err(StateError::new)?;
        self.wants_end = shown.follows;
        self.shown = Some(shown);
        Ok(())
    }
}

impl Table {
    /// Which of the new rows to show, if the table follows the time. `None` if the table can stay where it is.
    fn place_in(&self, rows: &Rows) -> Option<(usize, Align)> {
        let last = rows.count().checked_sub(1)?;
        if self.wants_end {
            return Some((last, Align::BOTTOM));
        }
        if !self.shown.as_ref().is_some_and(|shown| shown.follows) || self.drawn.is_empty() {
            return None;
        }
        if self.drawn.end >= self.rows.count() {
            return Some((last, Align::BOTTOM));
        }
        if self.drawn.start == 0 {
            return None;
        }
        // The first one that was drawn is hidden, at least in part.
        let first = self.rows.time(self.drawn.start + 1)?;
        Some((rows.row_at(first).min(last), Align::TOP))
    }

    /// Says what the table shows. Returns whether the user wants to save it.
    fn about(&mut self, ui: &mut Ui) -> bool {
        ui.horizontal(|ui| {
            let button = ui.button("Save as CSV…");
            if let Some(shown) = &self.shown {
                ui.label(&shown.view.title);
            }
            if let Some(problem) = &self.problem {
                if ui.button("Try again").clicked() {
                    self.fetch.restart();
                }
                ui.label(format!("There are no new values: {problem}."));
            } else if self.rows.is_reduced() {
                ui.weak(
                    "There are too many values to show each. These are the lowest and highest.",
                );
            } else {
                ui.weak(format!("{} rows", self.rows.count()));
            }
            button.clicked()
        })
        .inner
    }
}

impl TableDelegate for Table {
    fn prepare(&mut self, info: &PrefetchInfo) {
        let number = |row: u64| usize::try_from(row).unwrap_or(usize::MAX);
        self.drawn = number(info.visible_rows.start)..number(info.visible_rows.end);
    }

    fn header_cell_ui(&mut self, ui: &mut Ui, cell: &HeaderCellInfo) {
        let Some(index) = cell.col_range.start.checked_sub(1) else {
            margin(ui, |ui| {
                if cell.row_nr == 1 {
                    ui.strong("Time");
                }
            });
            return;
        };
        let Some(column) = self.rows.columns.get(index) else {
            return;
        };
        let (folder, name) = column.tag.rsplit_once('/').unwrap_or(("", &column.tag));
        let unit = column.series.as_ref().map(|series| series.unit.as_str());
        let text = match (cell.row_nr, unit) {
            (0, _) => RichText::new(folder).weak(),
            (_, None) => RichText::new(format!("{name} (does not exist)")).strong(),
            (_, Some("")) => RichText::new(name).strong(),
            (_, Some(unit)) => RichText::new(format!("{name}, {unit}")).strong(),
        };
        number_cell(ui, text);
    }

    fn cell_ui(&mut self, ui: &mut Ui, cell: &CellInfo) {
        let row = usize::try_from(cell.row_nr).unwrap_or(usize::MAX);
        let Some(time) = self.rows.time(row) else {
            return;
        };
        let Some(index) = cell.col_nr.checked_sub(1) else {
            let time = self.rows.time_text(row, &self.zone.0);
            margin(ui, |ui| {
                ui.label(time.unwrap_or_default());
            });
            return;
        };
        let text = match self.rows.columns.get(index).map(|column| column.at(time)) {
            Some(Cell::Value(value)) => RichText::new(number(value)),
            Some(Cell::Range(low, high)) => {
                RichText::new(format!("{} – {}", number(low), number(high)))
            }
            Some(Cell::Gap) => RichText::new("no value").weak(),
            Some(Cell::Empty) | None => return,
        };
        number_cell(ui, text);
    }

    fn default_row_height(&self) -> f32 {
        ROW_HEIGHT
    }
}

/// Numbers are easier to compare when they end at the same place.
fn number_cell(ui: &mut Ui, text: RichText) {
    margin(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = Label::new(text);
            // The table measures how wide the column has to be.
            let is_measured = ui.is_sizing_pass();
            ui.add(if is_measured {
                label.extend()
            } else {
                label.truncate()
            });
        });
    });
}

fn now() -> Time {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let micros = since.map(|since| since.as_micros()).unwrap_or_default();
    Time::try_from(micros).unwrap_or_default()
}

fn margin(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let frame = panework::egui::Frame::new().inner_margin(Margin::symmetric(6, 0));
    frame.show(ui, add_contents);
}

export_module!(Table);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
