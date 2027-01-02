//! Charts of the values of the data historian.
//!
//! Each chart is a copy of the panel `trend.chart`. The command `trend.new` opens one with the selected tags. Others
//! can be dropped on it, as items of the kind `historian.tag`. The values come from the service `historian.source`.
//!
//! When the user works with a chart, what it shows becomes the shell's selection, as an item of the kind
//! `historian.view`. Other modules can follow it, and the command `trend.copy` opens another chart that shows the same.
//! A right click opens the menu with the commands that all modules have for it. Its time range can be typed in, on the
//! page with its properties.
//!
//! The panel `trend.help` explains all this to the user. Its text is in `docs/charts.md`.
//!
//! Tags with different units are in plots of their own, one above the other. That is easier to read than several scales
//! in one plot.
#![forbid(unsafe_code)]

mod chart;
mod properties;
mod time;
mod view;

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use historian_data::{FOLLOWS, Message, TAG, Time, VALUES, VIEW, View};
use panework::egui::{CentralPanel, Label, ScrollArea, StrokeKind, Ui};
use panework::status_line::NoticeLevel;
use panework::{
    Answer, DropZone, Host, SelectionItem, StateError, UiModule, export_module, markdown,
};

use crate::chart::{Chart, MAX_LINES, Setup};
use crate::properties::Properties;
use crate::time::Clock;

const CHART: &str = "trend.chart";
const PROPERTIES: &str = "trend.properties";
const HELP: &str = "trend.help";
const HELP_TEXT: &str = include_str!("../docs/charts.md");
/// Longer lines are hard to read.
const HELP_WIDTH: f32 = 600.0;

#[derive(Default)]
struct Trend {
    /// By the ID of the panel.
    charts: BTreeMap<String, Chart>,
    /// Names of the tags that are selected in the shell.
    selected: Vec<String>,
    /// What the chart that is selected in the shell shows, and whether it follows the time.
    selected_view: Option<(View, bool)>,
    /// The ID of its panel.
    selected_chart: Option<String>,
    properties: Properties,
    clock: Clock,
}

impl UiModule for Trend {
    fn ui(&mut self, panel_id: &str, ui: &mut Ui, host: &Host) {
        if panel_id == PROPERTIES {
            self.properties(ui, host);
            return;
        }
        if panel_id == HELP {
            help(ui);
            return;
        }
        if !self.charts.contains_key(panel_id) {
            self.open(panel_id, &[], host);
        }
        let Some(chart) = self.charts.get_mut(panel_id) else {
            return;
        };
        let shown = CentralPanel::default().show(ui, |ui| {
            if let Some(wait) = chart.follow(now(), view::points(ui)) {
                let wait = Duration::from_micros(wait.unsigned_abs());
                ui.ctx().request_repaint_after(wait);
            }
            // Only what the user does counts as a change for other modules.
            let before = chart.setup().clone();
            let is_touched_long = contents(ui, chart, &self.clock);
            (before, view::points(ui), is_touched_long)
        });
        let (before, points, is_touched_long) = shown.inner;
        match host.drop_zone(ui.max_rect(), &[TAG]) {
            DropZone::Hovered => {
                let stroke = ui.visuals().selection.stroke;
                ui.painter()
                    .rect_stroke(ui.max_rect(), 0.0, stroke, StrokeKind::Inside);
            }
            DropZone::Dropped(items) => {
                add(chart, &names(&items), host);
            }
            _ => {}
        }
        let is_hovered = ui.rect_contains_pointer(ui.max_rect());
        let is_clicked = is_hovered && ui.input(|input| input.pointer.any_pressed());
        if chart.setup().tags != before.tags {
            // Fails only if the shell has closed the panel.
            let _ = host.set_panel(panel_id, &chart.title(), false);
        }
        let is_selected = chart.setup() != &before || is_clicked;
        if let Some(request) = chart.wanted(points)
            && chart.fetch.needs(&request)
        {
            match host.request_service(VALUES, &request) {
                Ok(id) => chart.fetch.asked(id, request),
                Err(error) => {
                    chart.fetch.failed(request);
                    chart.problem = Some(error.to_string());
                    // It is shown above what was drawn already.
                    ui.ctx().request_repaint();
                }
            }
        }
        if is_selected {
            self.select(panel_id, host);
        }
        let is_right_click = is_hovered && ui.input(|input| input.pointer.secondary_clicked());
        if is_right_click || is_touched_long {
            // It was selected when the button went down. If something else was selected since, there is no menu for it.
            let _ = host.show_context_menu();
        }
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        let (tags, range) = match (command_id, &self.selected_view) {
            ("trend.new", _) => (self.selected.clone(), None),
            ("trend.copy", Some((view, follows))) => {
                (view.tags.clone(), Some((view.from, view.to, *follows)))
            }
            _ => return,
        };
        match host.open_panel(CHART) {
            Ok(panel_id) => {
                self.open(&panel_id, &tags, host);
                if let (Some((from, to, follows)), Some(chart)) =
                    (range, self.charts.get_mut(&panel_id))
                {
                    chart.set_range(from, to);
                    chart.set_follows(follows, now());
                }
            }
            Err(error) => {
                let text = format!("There is no new chart: {error}.");
                // There is no other place to say it.
                let _ = host.notify(NoticeLevel::Warning, &text);
            }
        }
    }

    fn answered(&mut self, answer: Answer, _host: &Host) {
        for chart in self.charts.values_mut() {
            if let Some((request, values)) = chart.fetch.answered(|asked| answer.to(*asked)) {
                let tags = request.tags.clone();
                chart.show(tags, values.map_err(|error| error.to_string()));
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
        self.leave_properties();
        self.selected = names(items);
        let view = items.iter().find(|item| item.kind == VIEW);
        let follows = items.iter().any(|item| item.kind == FOLLOWS);
        let view = view.and_then(|item| View::decode(&item.data).ok());
        self.selected_view = view.map(|view| (view, follows));
        self.selected_chart = None;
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

    /// Makes what a chart shows the selection of the shell.
    fn select(&mut self, panel_id: &str, host: &Host) {
        if self.selected_chart.as_deref() != Some(panel_id) {
            self.leave_properties();
        }
        let Some(chart) = self.charts.get(panel_id) else {
            return;
        };
        let (view, follows) = (view(chart), chart.setup().follows);
        let mut items = vec![SelectionItem {
            kind: VIEW.to_owned(),
            // Can't fail for this type.
            data: view.encode().unwrap_or_default(),
        }];
        if follows {
            items.push(SelectionItem {
                kind: FOLLOWS.to_owned(),
                data: Vec::new(),
            });
        }
        // The shell tells only the others. If this fails, they go on with what was selected before.
        let _ = host.set_selection(&items);
        self.selected.clear();
        self.selected_view = Some((view, follows));
        self.selected_chart = Some(panel_id.to_owned());
    }

    /// Draws the page for the selected chart.
    fn properties(&mut self, ui: &mut Ui, host: &Host) {
        let panel_id = self.selected_chart.clone();
        let has_changed = CentralPanel::default().show(ui, |ui| {
            let chart = panel_id.as_ref().and_then(|id| self.charts.get_mut(id));
            let Some(chart) = chart else {
                ui.weak("The chart is not open any more.");
                return false;
            };
            self.properties.show(ui, chart, &self.clock, now())
        });
        if let Some(panel_id) = panel_id.filter(|_| has_changed.inner) {
            self.select(&panel_id, host);
        }
    }

    /// A time range that was typed in still counts for the chart that was selected until now.
    fn leave_properties(&mut self) {
        let chart = self.selected_chart.as_ref();
        if let Some(chart) = chart.and_then(|id| self.charts.get_mut(id)) {
            self.properties.finish(chart, &self.clock);
        }
        self.properties = Properties::default();
    }
}

fn help(ui: &mut Ui) {
    CentralPanel::default().show(ui, |ui| {
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(HELP_WIDTH));
                markdown::show(ui, HELP_TEXT);
            });
    });
}

/// Returns whether a finger has been on the plot for a while.
fn contents(ui: &mut Ui, chart: &mut Chart, clock: &Clock) -> bool {
    view::time_range(ui, chart, clock, now());
    if chart.setup().tags.is_empty() {
        ui.weak("Drag tags here. Or select them, and open a new chart from the File menu.");
        return false;
    }
    if let Some(removed) = view::legend(ui, chart) {
        chart.remove(&removed);
    }
    if let Some(problem) = &chart.problem {
        let text = format!("There are no new values: {problem}.");
        let button = ui.horizontal(|ui| {
            let button = ui.button("Try again");
            ui.add(Label::new(text).truncate());
            button
        });
        if button.inner.clicked() {
            chart.fetch.restart();
        }
    }
    view::plots(ui, chart, clock)
}

fn add(chart: &mut Chart, tags: &[String], host: &Host) {
    let left_out = chart.add(tags.iter().map(String::as_str));
    if left_out > 0 {
        let text = format!("A chart shows {MAX_LINES} tags at most. {left_out} had no place.");
        // If this fails, the user still sees which ones are there.
        let _ = host.notify(NoticeLevel::Info, &text);
    }
}

/// What others are told about this chart.
fn view(chart: &Chart) -> View {
    let setup = chart.setup();
    View {
        title: chart.title(),
        tags: setup.tags.iter().map(|tag| tag.name.clone()).collect(),
        from: setup.from,
        to: setup.to,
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

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
