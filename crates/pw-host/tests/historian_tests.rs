//! The modules of the data historian, working together. The values are calculated, so they are always the same.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use egui::{Context, Event, HoveredFile, Pos2, RawInput, Rect, Shape, UiBuilder, pos2, vec2};
use pw_host::{Catalogue, DialogChoice, Panel, StandardCommand, StateDir, Trust};
use pw_testing::{ModulesDir, button, click, hovered_file, secondary_button, wheel};
use serde_json::Value;
use tempfile::TempDir;

const NEW_CHART: &str = "trend.chart#1";

/// Looks at what others select and drop. Its saved state says what that was.
const LISTENER: &str = r#"{ "manifest_version": 1, "id": "listener", "version": "1.0.0", "abi": 2,
    "contributes": { "panels": [{ "id": "listener.main", "title": "T" }] } }"#;

/// A source that has no values. Its saved state says how often it was asked.
const NO_SOURCE: &str = r#"{ "manifest_version": 1, "id": "source", "version": "1.0.0", "abi": 2,
    "provides": [{ "service": "historian.source", "version": "1.0.0" }] }"#;

const SIZE: egui::Vec2 = vec2(1200.0, 800.0);
/// In the panel with the tags: the folder `Line 1/Boiler`, and the first tag in it.
const BOILER: Pos2 = pos2(120.0, 65.0);
const PRESSURE: Pos2 = pos2(120.0, 90.0);
/// The buttons to try again, from the corners of the chart and of the table.
const CHART_RETRY: egui::Vec2 = vec2(40.0, 68.0);
const TABLE_RETRY: egui::Vec2 = vec2(150.0, 14.0);
/// The button that removes the first of the tags in `BOILER`, from the corner of the chart.
const REMOVE_FIRST: egui::Vec2 = vec2(332.0, 42.0);
/// Where the tests put the panels.
const TAGS: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 800.0));
const CHART: Rect = Rect::from_min_max(pos2(300.0, 0.0), pos2(1200.0, 600.0));
const LISTENER_AT: Rect = Rect::from_min_max(pos2(300.0, 600.0), pos2(1200.0, 800.0));

struct Window {
    ctx: Context,
    catalogue: Catalogue,
    panels: BTreeMap<String, (Panel, Rect)>,
    time: f64,
    /// How much was painted in the last frame.
    vertices: usize,
    state: TempDir,
    _modules: ModulesDir,
}

impl Window {
    fn new() -> Self {
        Self::with_state(TempDir::new().unwrap())
    }

    /// With what the modules have saved there.
    fn with_state(state: TempDir) -> Self {
        Self::with_modules(ModulesDir::new().with_module("source"), state)
    }

    /// With a source among `modules`, and all the others.
    fn with_modules(modules: ModulesDir, state: TempDir) -> Self {
        let modules = modules
            .with_module("table")
            .with_module("tags")
            .with_module("trend")
            .with_module_as("listener", "crashy", LISTENER);
        let ctx = Context::default();
        let dir = Some(StateDir::new(state.path()));
        Self {
            catalogue: Catalogue::scan(&ctx, modules.path(), Trust::Anyone, dir),
            ctx,
            panels: BTreeMap::new(),
            time: 0.0,
            vertices: 0,
            state,
            _modules: modules,
        }
    }

    fn open(&mut self, panel_id: &str, place: Rect) {
        let panel = self.catalogue.create_panel(panel_id).unwrap();
        self.panels.insert(panel_id.to_owned(), (panel, place));
        self.settle();
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.frame_with_files(events, vec![]);
    }

    /// While the user holds files over the window.
    fn frame_with_files(&mut self, events: Vec<Event>, hovered_files: Vec<HoveredFile>) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            focused: true,
            events,
            hovered_files,
            ..RawInput::default()
        };
        let output = self.ctx.run_ui(input, |ui| {
            self.catalogue.find_dragged_files();
            for (panel, place) in self.panels.values_mut() {
                panel.show(&mut ui.new_child(UiBuilder::new().max_rect(*place)));
            }
            self.catalogue.show_drag();
        });
        let meshes = output.shapes.iter().map(|clipped| match &clipped.shape {
            Shape::Mesh(mesh) => mesh.vertices.len(),
            _ => 0,
        });
        self.vertices = meshes.sum();
        output.drop_without_applying_deltas();
        self.catalogue.deliver_changes();
        for (panel, _) in self.panels.values() {
            assert_eq!(panel.error(), None);
        }
    }

    /// Goes on until no module has drawn anything for a while, or waits for values. The source works on a thread.
    fn settle(&mut self) {
        let start = Instant::now();
        let mut quiet = 0;
        while quiet < 15 {
            assert!(start.elapsed() < Duration::from_secs(60), "never quiet");
            let before = self.drawn();
            self.frame(vec![]);
            let is_quiet = self.drawn() == before && !self.catalogue.has_open_requests();
            quiet = if is_quiet { quiet + 1 } else { 0 };
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// How many frames the modules have drawn.
    fn drawn(&self) -> u64 {
        self.panels.values().map(|(panel, _)| panel.frames()).sum()
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for step in [0.3, 0.6, 1.0, 1.0] {
            self.frame(vec![Event::PointerMoved(from + (to - from) * step)]);
        }
        self.frame(vec![button(to, false)]);
        self.settle();
    }

    fn click(&mut self, pos: Pos2) {
        for event in click(pos) {
            self.frame(vec![event]);
        }
        self.settle();
    }

    /// What the listener has seen last.
    fn seen(&self) -> String {
        self.saved("listener")
    }

    /// The saved state of a module.
    fn saved(&self, module: &str) -> String {
        self.catalogue.save();
        let file = format!("module-{module}.state");
        fs::read_to_string(self.state.path().join(file)).unwrap_or_default()
    }

    /// The names of the tags in a chart, in order.
    fn chart_tags(&self, panel_id: &str) -> Vec<String> {
        let charts: Value = serde_json::from_str(&self.saved("pw.trend")).unwrap();
        let tags = charts[panel_id]["tags"].as_array().unwrap().iter();
        let names = tags.map(|tag| tag["name"].as_str().unwrap().to_owned());
        names.collect()
    }

    /// The time range of a chart.
    fn chart_range(&self, panel_id: &str) -> (i64, i64) {
        let charts: Value = serde_json::from_str(&self.saved("pw.trend")).unwrap();
        let time = |name: &str| charts[panel_id][name].as_i64().unwrap();
        (time("from"), time("to"))
    }

    /// Runs the command for a new chart, and shows it.
    fn open_chart(&mut self) {
        self.catalogue.run_command("trend.new").unwrap();
        self.settle();
        assert_eq!(self.catalogue.take_panels_to_show(), [NEW_CHART]);
        self.open(NEW_CHART, CHART);
    }
}

#[test]
fn tags____folder_is_clicked____all_tags_in_it_are_selected() {
    let mut window = Window::new();
    window.open("listener.main", LISTENER_AT);
    window.open("tags.main", TAGS);

    window.click(BOILER);

    let kinds = ["historian.tag"; 3];
    assert_eq!(window.seen(), format!("selected {kinds:?}, number 1"));
}

#[test]
fn tags____tag_is_dragged____arrives_with_its_name() {
    let mut window = Window::new();
    window.open("listener.main", LISTENER_AT);
    window.open("tags.main", TAGS);

    window.drag(PRESSURE, LISTENER_AT.center());

    assert_eq!(window.seen(), r#"dropped "Line 1/Boiler/Pressure""#);
}

#[test]
fn tags____drag_is_refused____next_one_works() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.open("listener.main", LISTENER_AT);
    let files = || vec![hovered_file(Path::new("a.txt"))];

    // The shell has only one drag at a time.
    for event in [
        Event::PointerMoved(PRESSURE),
        button(PRESSURE, true),
        Event::PointerMoved(PRESSURE + vec2(30.0, 30.0)),
        Event::PointerMoved(PRESSURE + vec2(60.0, 60.0)),
        button(PRESSURE + vec2(60.0, 60.0), false),
    ] {
        window.frame_with_files(vec![event], files());
    }
    window.settle();
    assert_eq!(window.seen(), "");
    window.drag(PRESSURE, LISTENER_AT.center());

    assert_eq!(window.seen(), r#"dropped "Line 1/Boiler/Pressure""#);
}

#[test]
fn tags____search____leaves_what_matches() {
    let mut window = Window::new();
    window.open("listener.main", LISTENER_AT);
    window.open("tags.main", TAGS);

    // As the shell does it. The command puts the cursor in the search field.
    let (panel, _) = &window.panels["tags.main"];
    panel.request_focus(&window.ctx);
    let find = StandardCommand::Find;
    window.catalogue.run_in_panel("tags.main", find).unwrap();
    window.settle();
    window.frame(vec![Event::Text("weather humid".to_owned())]);
    window.settle();
    // The folder is at the top, with its only tag below.
    window.drag(BOILER, LISTENER_AT.center());

    assert_eq!(window.seen(), r#"dropped "Weather/Humidity""#);
}

#[test]
fn trend____tags_are_dropped____are_drawn() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.open_chart();
    let empty = window.vertices;

    window.drag(BOILER, CHART.center());

    let names = ["Pressure", "Temperature", "Water level"];
    let names = names.map(|name| format!("Line 1/Boiler/{name}"));
    assert_eq!(window.chart_tags(NEW_CHART), names);
    let title = window.catalogue.own_title(NEW_CHART);
    assert_eq!(title.as_deref(), Some("Pressure and 2 more"));
    // Each of the lines has hundreds of values.
    assert!(window.vertices > empty + 3000);
}

#[test]
fn trend____new_chart____has_the_selected_tags() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.click(PRESSURE);

    window.open_chart();

    let expected = ["Line 1/Boiler/Pressure"];
    assert_eq!(window.chart_tags(NEW_CHART), expected);
}

#[test]
fn trend____tag_is_removed____tab_says_so() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.click(BOILER);
    window.open_chart();
    let title = |window: &Window| window.catalogue.own_title(NEW_CHART).unwrap();
    assert_eq!(title(&window), "Pressure and 2 more");

    window.click(CHART.min + REMOVE_FIRST);

    assert_eq!(window.chart_tags(NEW_CHART).len(), 2);
    assert_eq!(title(&window), "Temperature and 1 more");
}

#[test]
fn trend____panel_is_closed____chart_is_forgotten() {
    let mut window = Window::new();
    window.open_chart();

    window.panels.remove(NEW_CHART);
    window.catalogue.close_panel(NEW_CHART);
    window.settle();

    assert_eq!(window.saved("pw.trend"), "{}");
}

#[test]
fn trend____state_is_impossible____starts_without_charts() {
    let state = TempDir::new().unwrap();
    let nothing = r#"{"trend.chart#1":{"tags":[],"from":5,"to":5}}"#;
    fs::write(state.path().join("module-pw.trend.state"), nothing).unwrap();
    let mut window = Window::with_state(state);

    // Opens as an empty chart.
    window.open(NEW_CHART, CHART);

    assert!(window.chart_tags(NEW_CHART).is_empty());
}

#[test]
fn trend____program_starts_again____charts_are_the_same() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.click(PRESSURE);
    window.open_chart();
    let saved = window.saved("pw.trend");
    let state = window.state;

    let mut window = Window::with_state(state);
    window.open(NEW_CHART, CHART);

    assert_eq!(window.saved("pw.trend"), saved);
    // It has asked for the values again.
    assert!(window.vertices > 1000);
}

#[test]
fn trend____wheel_and_dragging____change_the_time_range() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.click(PRESSURE);
    window.open_chart();
    let (from, to) = window.chart_range(NEW_CHART);

    window.frame(vec![Event::PointerMoved(CHART.center())]);
    window.frame(vec![wheel(100.0)]);
    window.settle();
    let (zoomed_from, zoomed_to) = window.chart_range(NEW_CHART);
    window.drag(CHART.center(), CHART.center() + vec2(200.0, 0.0));
    let (moved_from, moved_to) = window.chart_range(NEW_CHART);

    assert!(from < zoomed_from && zoomed_to < to);
    // Dragging to the right shows what was before, and as much of it.
    assert!(moved_from < zoomed_from);
    let change = (moved_to - moved_from) - (zoomed_to - zoomed_from);
    assert!(change.abs() < 10, "{change}");
}

#[test]
fn trend____chart_is_used____is_selected_and_can_be_copied() {
    let mut window = Window::new();
    window.open("listener.main", LISTENER_AT);
    window.open("tags.main", TAGS);
    window.click(PRESSURE);
    window.open_chart();
    window.frame(vec![Event::PointerMoved(CHART.center())]);
    window.frame(vec![wheel(100.0)]);
    window.settle();
    assert!(window.seen().starts_with(r#"selected ["historian.view"]"#));

    window.catalogue.run_command("trend.copy").unwrap();
    window.settle();

    let copy = "trend.chart#2";
    assert_eq!(window.catalogue.take_panels_to_show(), [copy]);
    assert_eq!(window.chart_tags(copy), window.chart_tags(NEW_CHART));
    assert_eq!(window.chart_range(copy), window.chart_range(NEW_CHART));
}

#[test]
fn tags____right_click____has_the_command_of_the_charts() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);

    for event in [
        Event::PointerMoved(PRESSURE),
        secondary_button(PRESSURE, true),
        secondary_button(PRESSURE, false),
    ] {
        window.frame(vec![event]);
    }

    let menu = window.catalogue.context_menu().unwrap();
    let commands = menu.groups.concat();
    let ids: Vec<&str> = commands.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["trend.new"]);
    window.open_chart();
    assert_eq!(window.chart_tags(NEW_CHART), ["Line 1/Boiler/Pressure"]);
}

#[test]
fn tags____double_click____opens_a_chart() {
    let mut window = Window::new();
    window.open("tags.main", TAGS);

    for event in click(PRESSURE).into_iter().chain(click(PRESSURE)) {
        window.frame(vec![event]);
    }
    window.settle();

    assert_eq!(window.catalogue.take_panels_to_show(), [NEW_CHART]);
    assert_eq!(window.chart_tags(NEW_CHART), ["Line 1/Boiler/Pressure"]);
}

/// Opens a chart of the pressure, and the table instead of the listener. The table shows nothing yet.
fn chart_and_table() -> Window {
    let mut window = Window::new();
    window.open("tags.main", TAGS);
    window.click(PRESSURE);
    window.open_chart();
    window.open("table.main", LISTENER_AT);
    window
}

#[test]
fn table____chart_is_clicked____shows_its_values() {
    let mut window = chart_and_table();
    let empty = window.vertices;

    window.click(CHART.center());

    // Some rows with a time and a value.
    assert!(window.vertices > empty + 300, "{empty} {}", window.vertices);
}

#[test]
fn table____is_saved____file_has_every_value() {
    let mut window = chart_and_table();
    window.click(CHART.center());
    let (from, to) = window.chart_range(NEW_CHART);
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("pressure.csv");

    window.catalogue.run_command("table.save").unwrap();
    window.settle();
    let dialog = window.catalogue.dialogs()[0].id;
    let choice = DialogChoice::File(path.clone());
    window.catalogue.answer_dialog(dialog, choice);
    let start = Instant::now();
    while window.catalogue.notices().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20));
        window.settle();
    }

    assert_eq!(
        window.catalogue.notices()[0].text,
        "pressure.csv has been saved, with 3600 rows."
    );
    let text = fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "time,UTC offset,Line 1/Boiler/Pressure (bar)");
    // One for each second.
    assert_eq!(lines.len(), 1 + 3600);
    assert_eq!(to - from, 3600 * 1_000_000);
}

#[test]
fn table____dialog_is_closed____nothing_happens_and_it_works_again() {
    let mut window = chart_and_table();
    window.click(CHART.center());

    for _ in 0..2 {
        window.catalogue.run_command("table.save").unwrap();
        window.settle();
        let dialog = window.catalogue.dialogs()[0].id;
        window
            .catalogue
            .answer_dialog(dialog, DialogChoice::Nothing);
        window.settle();
    }

    assert!(window.catalogue.notices().is_empty());
    assert!(window.catalogue.dialogs().is_empty());
}

#[test]
fn source____has_no_values____is_asked_again_only_by_the_user() {
    let state = TempDir::new().unwrap();
    let chart = r#"{"trend.chart#1":{"tags":[{"name":"a/b","color":0}],"from":0,"to":9000000}}"#;
    fs::write(state.path().join("module-pw.trend.state"), chart).unwrap();
    let modules = ModulesDir::new().with_module_as("source", "crashy", NO_SOURCE);
    let mut window = Window::with_modules(modules, state);
    window.open(NEW_CHART, CHART);
    window.open("table.main", LISTENER_AT);

    // Moving the pointer draws the chart, but asks for nothing.
    window.frame(vec![Event::PointerMoved(CHART.center())]);
    window.settle();
    assert_eq!(window.saved("source"), "refused 1 requests");
    window.click(CHART.min + CHART_RETRY);
    // Once more for the chart, and once for the table, which shows the chart since that click.
    assert_eq!(window.saved("source"), "refused 3 requests");
    window.click(LISTENER_AT.min + TABLE_RETRY);
    assert_eq!(window.saved("source"), "refused 4 requests");
}
