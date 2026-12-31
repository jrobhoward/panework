//! Charts of the values of the data historian.
//!
//! Each chart is a copy of the panel `trend.chart`. The command `trend.new` opens one with the selected tags. Others
//! can be dropped on it, as items of the kind `historian.tag`. The values come from the service `historian.source`.
//!
//! Tags with different units are in plots of their own, one above the other. That is easier to read than several scales
//! in one plot.
#![forbid(unsafe_code)]

mod chart;
mod time;
mod view;

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use historian_data::{Message, SERVICE, TAG, Time, VALUES, Values};
use modshell_sdk::egui::{CentralPanel, StrokeKind, Ui};
use modshell_sdk::status_line::NoticeLevel;
use modshell_sdk::{
    DropZone, Host, RequestId, SelectionItem, ServiceError, StateError, UiModule, export_module,
};

use crate::chart::{Chart, MAX_LINES, Setup};
use crate::time::Clock;

const CHART: &str = "trend.chart";

#[derive(Default)]
struct Trend {
    /// By the ID of the panel.
    charts: BTreeMap<String, Chart>,
    /// Names of the tags that are selected in the shell.
    selected: Vec<String>,
    clock: Clock,
}

impl UiModule for Trend {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if !self.charts.contains_key(panel_id) {
            self.open(panel_id, &[], host);
        }
        let Some(chart) = self.charts.get_mut(panel_id) else {
            return;
        };
        let points = CentralPanel::default().show(ui, |ui| {
            contents(ui, chart, &self.clock);
            view::points(ui)
        });
        match host.drop_zone(ui.max_rect(), &[TAG]) {
            DropZone::Hovered => {
                let stroke = ui.visuals().selection.stroke;
                ui.painter()
                    .rect_stroke(ui.max_rect(), 0.0, stroke, StrokeKind::Inside);
            }
            DropZone::Dropped(items) => {
                add(chart, &names(&items), host);
                let _ = host.set_panel(panel_id, &chart.title(), false);
            }
            _ => {}
        }
        if let Some(request) = chart.wanted(points.inner)
            && chart.fetch.needs(&request)
        {
            match host.request_service(SERVICE, VALUES, &request.encode()) {
                Ok(id) => chart.fetch.asked(id, request),
                Err(error) => chart.problem = Some(error.to_string()),
            }
        }
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        if command_id != "trend.new" {
            return;
        }
        match host.open_panel(CHART) {
            Ok(panel_id) => {
                let selected = self.selected.clone();
                self.open(&panel_id, &selected, host);
            }
            Err(error) => {
                let text = format!("There is no new chart: {error}.");
                // There is no other place to say it.
                let _ = host.notify(NoticeLevel::Warning, &text);
            }
        }
    }

    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, _host: &Host) {
        for chart in self.charts.values_mut() {
            if let Some(request) = chart.fetch.answered(&id) {
                let tags = request.tags.clone();
                let values = answer.map_err(|error| error.to_string());
                let values = values
                    .and_then(|bytes| Values::decode(&bytes).map_err(|error| error.to_string()));
                chart.show(tags, values);
                return;
            }
        }
    }

    fn service_changed(&mut self, _service: &str, _host: &Host) {
        for chart in self.charts.values_mut() {
            chart.fetch.restart();
        }
    }

    fn selection_changed(&mut self, items: &[SelectionItem], _host: &Host) {
        self.selected = names(items);
    }

    fn panel_closed(&mut self, panel_id: &str, _host: &Host) {
        self.charts.remove(panel_id);
    }

    fn save_state(&mut self) -> Vec<u8> {
        let charts = self.charts.iter().map(|(id, chart)| (id, chart.setup()));
        let charts: BTreeMap<&String, &Setup> = charts.collect();
        // Can't fail: there are only texts and whole numbers.
        serde_json::to_vec(&charts).unwrap_or_default()
    }

    fn restore_state(&mut self, state: &[u8]) -> Result<(), StateError> {
        let charts: BTreeMap<String, Setup> =
            serde_json::from_slice(state).map_err(StateError::new)?;
        if !charts.values().all(Setup::is_valid) {
            return Err(StateError::new("a chart shows something impossible"));
        }
        let charts = charts.into_iter();
        self.charts = charts.map(|(id, setup)| (id, setup.into())).collect();
        Ok(())
    }
}

impl Trend {
    fn open(&mut self, panel_id: &str, tags: &[String], host: &Host) {
        let mut chart = Chart::new(now());
        add(&mut chart, tags, host);
        // Fails only if the shell has closed the panel, and then it has no title.
        let _ = host.set_panel(panel_id, &chart.title(), false);
        self.charts.insert(panel_id.to_owned(), chart);
    }
}

fn contents(ui: &mut Ui, chart: &mut Chart, clock: &Clock) {
    let setup = chart.setup();
    ui.label(clock.range(setup.from, setup.to));
    if setup.tags.is_empty() {
        ui.weak("Drag tags here. Or select them, and open a new chart from the File menu.");
        return;
    }
    if let Some(removed) = view::legend(ui, chart) {
        chart.remove(&removed);
    }
    if let Some(problem) = &chart.problem {
        ui.label(format!("There are no new values: {problem}."));
    }
    view::plots(ui, chart, clock);
}

fn add(chart: &mut Chart, tags: &[String], host: &Host) {
    let left_out = chart.add(tags.iter().map(String::as_str));
    if left_out > 0 {
        let text = format!("A chart shows {MAX_LINES} tags at most. {left_out} had no place.");
        // If this fails, the user still sees which ones are there.
        let _ = host.notify(NoticeLevel::Info, &text);
    }
}

fn names(items: &[SelectionItem]) -> Vec<String> {
    let tags = items.iter().filter(|item| item.kind == TAG);
    let names = tags.filter_map(|item| String::from_utf8(item.data.clone()).ok());
    names.collect()
}

fn now() -> Time {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let micros = since.map(|since| since.as_micros()).unwrap_or_default();
    Time::try_from(micros).unwrap_or_default()
}

export_module!(Trend);
