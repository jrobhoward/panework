//! The alarms of the data historian, as a list. The most urgent ones are at the top.
//!
//! While the pointer is in the panel, each alarm stays where it is, and new ones come at the end. Otherwise another one
//! could move under the pointer just before a click, and would be acknowledged unseen.
//!
//! They come from the service `historian.alarms`, which also acknowledges them. The module starts with the shell. So
//! the status line says how many wait for that, and a notification tells of each that was raised, also if the panel was
//! never open.
#![forbid(unsafe_code)]

mod raised;

use std::collections::{BTreeMap, HashMap};
use std::thread;
use std::time::Instant;

use historian_data::{
    ACKNOWLEDGE, ALARM_SERVICE, ALARMS, Alarm, AlarmList, AlarmState, Message, Time,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use modshell_sdk::egui::{
    Align, Button, CentralPanel, Color32, Label, Layout, RichText, ScrollArea, Sense, Ui, vec2,
};
use modshell_sdk::status_line::NoticeLevel;
use modshell_sdk::{Host, RequestId, ServiceError, UiModule, export_module};

use crate::raised::{Due, Raised};

/// Widths of the columns in points. The name gets the rest, but at least as much as the time.
const STATE_WIDTH: f32 = 110.0;
const VALUE_WIDTH: f32 = 120.0;
const TIME_WIDTH: f32 = 140.0;
const BUTTON_WIDTH: f32 = 100.0;
const DOT: f32 = 4.0;

struct Alarms {
    alarms: Loading,
    /// The names of those that are being acknowledged.
    asked: BTreeMap<String, RequestId>,
    /// Why the last one was not acknowledged.
    problem: Option<String>,
    /// Whether the alarms could be in another order than the one of their urgency.
    is_unsorted: bool,
    /// How many alarms the status line speaks of.
    said: usize,
    raised: Raised,
    /// Whether a thread will wake the module when there is something to tell.
    is_waiting: bool,
    zone: TimeZone,
}

/// The alarms, on their way from the source.
#[derive(Default)]
enum Loading {
    /// Nobody has asked yet.
    #[default]
    Wanted,
    /// The ones from before are shown meanwhile.
    Asked(RequestId, Vec<Alarm>),
    Here(Vec<Alarm>),
    /// They have changed. These are the ones from before.
    Old(Vec<Alarm>),
    Failed(String),
}

impl Default for Alarms {
    fn default() -> Self {
        Self {
            alarms: Loading::Wanted,
            asked: BTreeMap::new(),
            problem: None,
            is_unsorted: false,
            said: 0,
            raised: Raised::default(),
            is_waiting: false,
            zone: TimeZone::system(),
        }
    }
}

impl UiModule for Alarms {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, host: &Host) {
        self.ask(host);
        CentralPanel::default().show(ui, |ui| self.contents(ui, host));
    }

    /// The first call comes right after the module was loaded, the others from the thread that waits.
    fn woken(&mut self, host: &Host) {
        self.ask(host);
        if self.is_waiting {
            self.is_waiting = false;
            self.tell(host);
        }
    }

    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, host: &Host) {
        if let Loading::Asked(asked, before) = &self.alarms
            && *asked == id
        {
            let alarms = answer.map_err(|error| error.to_string());
            let list = alarms
                .and_then(|bytes| AlarmList::decode(&bytes).map_err(|error| error.to_string()));
            self.alarms = match list {
                Ok(list) => {
                    self.is_unsorted = true;
                    Loading::Here(in_order_of(before, list.alarms))
                }
                Err(reason) => Loading::Failed(reason),
            };
            if let Loading::Here(alarms) = &self.alarms {
                self.raised.hear(alarms);
            }
            self.say(host);
            self.tell(host);
            return;
        }
        let name = self.asked.iter().find(|(_, asked)| **asked == id);
        if let Some(name) = name.map(|(name, _)| name.clone()) {
            self.asked.remove(&name);
            let error = answer.err();
            self.problem = error.map(|error| format!("{name} was not acknowledged: {error}."));
        }
    }

    fn service_changed(&mut self, _service: &str, host: &Host) {
        self.alarms = match std::mem::take(&mut self.alarms) {
            Loading::Here(alarms) | Loading::Asked(_, alarms) | Loading::Old(alarms) => {
                Loading::Old(alarms)
            }
            Loading::Wanted | Loading::Failed(_) => Loading::Wanted,
        };
        // Also if the panel is hidden, since the status line speaks of them.
        self.ask(host);
    }
}

impl Alarms {
    /// Asks for the alarms if there are other ones than those that are here.
    fn ask(&mut self, host: &Host) {
        let before = match &mut self.alarms {
            Loading::Wanted => Vec::new(),
            Loading::Old(alarms) => std::mem::take(alarms),
            _ => return,
        };
        self.alarms = match host.request_service(ALARM_SERVICE, ALARMS, b"") {
            Ok(id) => Loading::Asked(id, before),
            Err(error) => Loading::Failed(error.to_string()),
        };
    }

    /// Has the status line say how many alarms somebody should look at.
    fn say(&mut self, host: &Host) {
        let count = match &self.alarms {
            Loading::Here(alarms) => alarms.iter().filter(|alarm| alarm.state.is_new()).count(),
            _ => 0,
        };
        if count != self.said {
            self.said = count;
            let text = if count == 0 {
                String::new()
            } else {
                format!("Alarms to acknowledge: {count}")
            };
            // The panel says it too.
            let _ = host.set_status(&text);
        }
    }

    /// Tells the user of alarms that were raised, now or a little later.
    fn tell(&mut self, host: &Host) {
        let now = Instant::now();
        if let Due::Now(text) = self.raised.due(now) {
            // Fails if the user has not closed the last twenty, for example.
            let has_worked = host.notify(NoticeLevel::Warning, &text).is_ok();
            self.raised.was_told(now, has_worked);
        }
        if let Due::Later(time) = self.raised.due(now)
            && !self.is_waiting
        {
            self.is_waiting = true;
            let host = host.clone();
            // The shell wakes a module only if a thread asks for it.
            thread::spawn(move || {
                thread::sleep(time);
                host.request_repaint();
            });
        }
    }

    fn contents(&mut self, ui: &mut Ui, host: &Host) {
        let is_pointed_at = ui.rect_contains_pointer(ui.max_rect());
        if !is_pointed_at
            && let Loading::Here(alarms) = &mut self.alarms
            && std::mem::take(&mut self.is_unsorted)
        {
            alarms.sort_by(|a, b| (a.state, &a.name).cmp(&(b.state, &b.name)));
        }
        let alarms = match &self.alarms {
            Loading::Here(alarms) => alarms,
            Loading::Asked(_, alarms) | Loading::Old(alarms) if !alarms.is_empty() => alarms,
            Loading::Failed(reason) => {
                ui.label(format!("There are no alarms to show: {reason}."));
                if ui.button("Try again").clicked() {
                    self.alarms = Loading::Wanted;
                }
                return;
            }
            _ => {
                ui.weak("Waiting for the alarms…");
                return;
            }
        };
        let count = |is_wanted: fn(AlarmState) -> bool| {
            let alarms = alarms.iter();
            alarms.filter(|alarm| is_wanted(alarm.state)).count()
        };
        let new = count(AlarmState::is_new);
        let active = count(|state| matches!(state, AlarmState::Active | AlarmState::Acknowledged));
        ui.label(format!(
            "{active} of {} active, {new} to acknowledge",
            alarms.len()
        ));
        if let Some(problem) = &self.problem {
            ui.label(problem);
        }
        ui.separator();
        let mut wanted = None;
        // Only the visible rows are drawn, which works because they all have the same height.
        let height = ui.spacing().interact_size.y;
        let area = ScrollArea::both().auto_shrink(false);
        area.show_rows(ui, height, alarms.len(), |ui, rows| {
            for alarm in alarms.get(rows).unwrap_or_default() {
                let is_asked = self.asked.contains_key(&alarm.name);
                if row(ui, alarm, is_asked, &self.zone) {
                    wanted = Some(alarm.name.clone());
                }
            }
        });
        if let Some(name) = wanted {
            let sent = host.request_service(ALARM_SERVICE, ACKNOWLEDGE, name.as_bytes());
            self.problem = match sent {
                Ok(id) => {
                    self.asked.insert(name, id);
                    None
                }
                Err(error) => Some(format!("{name} was not acknowledged: {error}.")),
            };
        }
    }
}

/// Puts alarms in the order that they had before. New ones come at the end.
fn in_order_of(before: &[Alarm], mut alarms: Vec<Alarm>) -> Vec<Alarm> {
    let places = before.iter().enumerate();
    let places: HashMap<&str, usize> = places
        .map(|(place, alarm)| (alarm.name.as_str(), place))
        .collect();
    // Others stay in the order of their names.
    alarms.sort_by_key(|alarm| {
        places
            .get(alarm.name.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });
    alarms
}

/// Returns whether the user wants to acknowledge the alarm.
fn row(ui: &mut Ui, alarm: &Alarm, is_asked: bool, zone: &TimeZone) -> bool {
    let others = STATE_WIDTH + VALUE_WIDTH + TIME_WIDTH + BUTTON_WIDTH;
    let space = 4.0 * ui.spacing().item_spacing.x;
    let name_width = (ui.available_width() - others - space).max(TIME_WIDTH);
    let (state, color) = match alarm.state {
        AlarmState::Active => ("Active", ui.visuals().error_fg_color),
        AlarmState::Cleared => ("Over", ui.visuals().warn_fg_color),
        AlarmState::Acknowledged => ("Acknowledged", ui.visuals().text_color()),
        AlarmState::Normal => ("Normal", Color32::TRANSPARENT),
    };
    let is_normal = alarm.state == AlarmState::Normal;
    let text = |text: &str| {
        let text = RichText::new(text);
        if is_normal { text.weak() } else { text }
    };
    ui.push_id(&alarm.name, |ui| {
        ui.horizontal(|ui| {
            cell(ui, STATE_WIDTH, |ui| {
                let size = vec2(2.0 * DOT, 2.0 * DOT);
                let (place, _) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter().circle_filled(place.center(), DOT, color);
                ui.label(text(state));
            });
            cell(ui, name_width, |ui| {
                ui.add(Label::new(text(&alarm.name)).truncate());
            });
            cell(ui, VALUE_WIDTH, |ui| {
                ui.add(Label::new(text(&alarm.value)).truncate());
            });
            cell(ui, TIME_WIDTH, |ui| {
                let changed = alarm.changed.map(|time| time_text(time, zone));
                ui.label(text(&changed.unwrap_or_default()));
            });
            alarm.state.is_new()
                && ui
                    .add_enabled(!is_asked, Button::new("Acknowledge"))
                    .clicked()
        })
        .inner
    })
    .inner
}

fn cell(ui: &mut Ui, width: f32, contents: impl FnOnce(&mut Ui)) {
    let size = vec2(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(width);
        contents(ui);
    });
}

/// In local time. Empty if it is too far away.
fn time_text(time: Time, zone: &TimeZone) -> String {
    let time = Timestamp::from_microsecond(time).ok();
    let time = time.map(|time| time.to_zoned_datetime(zone.clone()));
    let text = time.map(|time| time.strftime("%Y-%m-%d %H:%M:%S").to_string());
    text.unwrap_or_default()
}

export_module!(Alarms);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
