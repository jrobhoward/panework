//! The values of the data historian as numbers.
//!
//! The panel shows the values of the chart that the user worked with last: the item of the kind `historian.view` that
//! was selected last. The values come from the service `historian.source`. The command `table.save` saves them as a CSV
//! file.
#![forbid(unsafe_code)]

mod export;
mod rows;

use historian_data::{Fetch, Message, SERVICE, VALUES, VIEW, Values, ValuesRequest, View, number};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use modshell_sdk::egui::{Align, CentralPanel, Id, Label, Layout, Margin, Panel, RichText, Ui};
use modshell_sdk::{
    Host, RequestId, SelectionItem, ServiceError, StateError, UiModule, export_module,
};

use egui_table::{CellInfo, Column, HeaderCellInfo, HeaderRow, TableDelegate};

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
    view: Option<View>,
    fetch: Fetch<RequestId>,
    rows: Rows,
    /// Why there are no values for what is wanted now.
    problem: Option<String>,
    zone: Zone,
    export: Export,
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
        if self.view.is_none() {
            CentralPanel::default().show(ui, |ui| {
                ui.weak("Click on a chart to see its values here.");
            });
            return;
        }
        let top = Panel::top("about").show(ui, |ui| self.about(ui));
        let Some(view) = &self.view else {
            return;
        };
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
            match host.request_service(SERVICE, VALUES, &request.encode()) {
                Ok(id) => self.fetch.asked(id, request),
                Err(error) => {
                    self.fetch.failed(request);
                    self.problem = Some(error.to_string());
                    // It is shown above, which was drawn already.
                    ui.ctx().request_repaint();
                }
            }
        }
        let frame = modshell_sdk::egui::Frame::new();
        CentralPanel::default().frame(frame).show(ui, |ui| {
            let columns = self.rows.columns.iter().map(|column| {
                let width = VALUE_WIDTH..=MAX_WIDTH;
                let id = Id::unique(("table", &column.tag));
                Column::new(VALUE_WIDTH).range(width).id(id).resizable(true)
            });
            let time = Column::new(TIME_WIDTH).resizable(true);
            let columns: Vec<Column> = std::iter::once(time).chain(columns).collect();
            egui_table::Table::new()
                .num_rows(self.rows.count() as u64)
                .columns(columns)
                .num_sticky_cols(1)
                .headers([HeaderRow::new(ROW_HEIGHT), HeaderRow::new(ROW_HEIGHT)])
                .show(ui, self);
        });
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        if command_id == "table.save"
            && let Some(view) = &self.view
        {
            self.export.start(view, host);
        }
    }

    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, host: &Host) {
        let Some(request) = self.fetch.answered(&id) else {
            self.export.answered(id, answer, host);
            return;
        };
        let values = answer.map_err(|error| error.to_string());
        let values =
            values.and_then(|bytes| Values::decode(&bytes).map_err(|error| error.to_string()));
        let rows = values.and_then(|values| {
            let rows = Rows::new(request, values);
            rows.ok_or_else(|| "the source has sent something else".to_owned())
        });
        match rows {
            Ok(rows) => (self.rows, self.problem) = (rows, None),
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
            self.view = Some(view);
        }
    }

    fn save_state(&mut self) -> Vec<u8> {
        self.view.as_ref().map(View::encode).unwrap_or_default()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        self.view = if state.is_empty() {
            None
        } else {
            Some(View::decode(state).map_err(StateError::new)?)
        };
        Ok(())
    }
}

impl Table {
    /// Says what the table shows. Returns whether the user wants to save it.
    fn about(&mut self, ui: &mut Ui) -> bool {
        ui.horizontal(|ui| {
            let button = ui.button("Save as CSV…");
            if let Some(view) = &self.view {
                ui.label(&view.title);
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
            let time = Timestamp::from_microsecond(time);
            let time = time.map(|time| time.to_zoned_datetime(self.zone.0.clone()));
            let time = time.map(|time| time.strftime("%Y-%m-%d %H:%M:%S%.f").to_string());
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

fn margin(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let frame = modshell_sdk::egui::Frame::new().inner_margin(Margin::symmetric(6, 0));
    frame.show(ui, add_contents);
}

export_module!(Table);
