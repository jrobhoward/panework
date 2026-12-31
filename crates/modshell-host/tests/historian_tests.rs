//! The modules of the data historian, working together. The values are calculated, so they are always the same.
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml covers only #[test] functions, not the helpers here"
)]

use std::collections::BTreeMap;
use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use egui::{Context, Event, Pos2, RawInput, Rect, UiBuilder, pos2, vec2};
use modshell_host::{Catalogue, Panel, StandardCommand, StateDir, Trust};
use modshell_testing::{ModulesDir, button, click};
use tempfile::TempDir;

/// Looks at what others select and drop. Its saved state says what that was.
const LISTENER: &str = r#"{ "manifest_version": 1, "id": "listener", "version": "1.0.0", "abi": 1,
    "contributes": { "panels": [{ "id": "listener.main", "title": "T" }] } }"#;

const SIZE: egui::Vec2 = vec2(1200.0, 800.0);
/// In the panel with the tags: the folder `Line 1/Boiler`, and the first tag in it.
const BOILER: Pos2 = pos2(120.0, 65.0);
const PRESSURE: Pos2 = pos2(120.0, 90.0);
/// Where the tests put the panels.
const TAGS: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 800.0));
const LISTENER_AT: Rect = Rect::from_min_max(pos2(300.0, 600.0), pos2(1200.0, 800.0));

struct Window {
    ctx: Context,
    catalogue: Catalogue,
    panels: BTreeMap<String, (Panel, Rect)>,
    time: f64,
    state: TempDir,
    _modules: ModulesDir,
}

impl Window {
    fn new() -> Self {
        let modules = ModulesDir::new()
            .with_module("source")
            .with_module("tags")
            .with_module_as("listener", "crashy", LISTENER);
        let state = TempDir::new().unwrap();
        let ctx = Context::default();
        let dir = Some(StateDir::new(state.path()));
        Self {
            catalogue: Catalogue::scan(&ctx, modules.path(), Trust::Anyone, dir),
            ctx,
            panels: BTreeMap::new(),
            time: 0.0,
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
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            focused: true,
            events,
            ..RawInput::default()
        };
        let output = self.ctx.run_ui(input, |ui| {
            self.catalogue.find_dragged_files();
            for (panel, place) in self.panels.values_mut() {
                panel.show(&mut ui.new_child(UiBuilder::new().max_rect(*place)));
            }
            self.catalogue.show_drag();
        });
        output.drop_without_applying_deltas();
        self.catalogue.deliver_changes();
        for (panel, _) in self.panels.values() {
            assert_eq!(panel.error(), None);
        }
    }

    /// Goes on until no module has drawn anything for a while. The source works on a thread.
    fn settle(&mut self) {
        let start = Instant::now();
        let mut quiet = 0;
        while quiet < 15 {
            assert!(start.elapsed() < Duration::from_secs(20), "never quiet");
            let before = self.drawn();
            self.frame(vec![]);
            quiet = if self.drawn() == before { quiet + 1 } else { 0 };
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
        self.catalogue.save();
        fs::read_to_string(self.state.path().join("module-listener.state")).unwrap_or_default()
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
