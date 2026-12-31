//! The nodes of a cluster of bulkhead: what each of them is, who hears whom, their apps, and what has happened.
//!
//! Each node is shown with what it says itself. While something fails, they can disagree, and then the panel shows that.
//!
//! All of it comes from the service `bulkhead.cluster`. The one command is a planned switchover, which the user has to
//! confirm.
#![forbid(unsafe_code)]

mod diagram;
mod handover;
mod text;

use std::collections::BTreeSet;

use cluster_data::{App, Cluster, Node, SERVICE, STATE, SWITCHOVER};
use jiff::tz::TimeZone;
use modshell_sdk::dialogs::chosen_button;
use modshell_sdk::egui::{Button, CentralPanel, Grid, Panel, ScrollArea, Ui};
use modshell_sdk::{Host, RequestId, ServiceError, UiModule, export_module};

use crate::handover::{Handover, Plan};
use crate::text::time_text;

const SWITCH_OVER: &str = "topology.switch-over";
/// The least width of a column with apps.
const COLUMN: f32 = 90.0;

struct Topology {
    /// `None` until the first answer. An error is a reason for the user.
    cluster: Option<Result<Cluster, String>>,
    /// The request that is not answered yet.
    asked: Option<RequestId>,
    /// Whether to ask, since nobody has or since something has changed.
    is_old: bool,
    handover: Handover,
    zone: TimeZone,
}

impl Default for Topology {
    fn default() -> Self {
        Self {
            cluster: None,
            asked: None,
            is_old: true,
            handover: Handover::None,
            zone: TimeZone::system(),
        }
    }
}

impl UiModule for Topology {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, host: &Host) {
        self.ask(host);
        let is_wanted = match &self.cluster {
            None => {
                CentralPanel::default().show(ui, |ui| ui.weak("Waiting for the cluster…"));
                false
            }
            Some(Err(reason)) => {
                CentralPanel::default().show(ui, |ui| ui.label(format!("{reason}.")));
                false
            }
            Some(Ok(cluster)) => self.contents(ui, cluster),
        };
        if is_wanted {
            self.switch_over(host);
        }
    }

    fn command(&mut self, command_id: &str, host: &Host) {
        if command_id == SWITCH_OVER {
            self.switch_over(host);
        }
    }

    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, host: &Host) {
        if self.asked == Some(id) {
            self.asked = None;
            let cluster = answer.map_err(|error| error.to_string());
            let cluster = cluster
                .and_then(|bytes| Cluster::decode(&bytes).map_err(|error| error.to_string()));
            let cluster = cluster.and_then(|cluster| match cluster.problem {
                Some(problem) => Err(problem),
                None => Ok(cluster),
            });
            if let Ok(cluster) = &cluster {
                self.handover.follow(cluster);
            }
            self.cluster = Some(cluster);
            self.ask(host);
            return;
        }
        self.handover = match std::mem::take(&mut self.handover) {
            Handover::Asking { id: asked, plan } if asked == id => {
                // The first button is the one that does it.
                if chosen_button(answer) == Ok(Some(0)) {
                    Self::send(plan, host)
                } else {
                    Handover::None
                }
            }
            Handover::Sent { id: sent, plan } if sent == id => match answer {
                Ok(_) => Handover::UnderWay(plan),
                Err(error) => {
                    let reason = format!("Telling {} to hand over: {error}.", plan.from);
                    Handover::failed(reason, Some(plan))
                }
            },
            other => other,
        };
        if let Some(Ok(cluster)) = &self.cluster {
            // The news can have been faster than the answer.
            self.handover.follow(cluster);
        }
    }

    fn service_changed(&mut self, _service: &str, host: &Host) {
        self.is_old = true;
        if self.cluster.is_some() {
            self.ask(host);
        }
    }
}

impl Topology {
    /// Asks how the cluster is if it can be different by now. There is one request at a time.
    fn ask(&mut self, host: &Host) {
        if !self.is_old || self.asked.is_some() {
            return;
        }
        self.is_old = false;
        match host.request_service(SERVICE, STATE, b"") {
            Ok(id) => self.asked = Some(id),
            Err(error) => self.cluster = Some(Err(error.to_string())),
        }
    }

    /// Asks the user whether the primary should hand over.
    fn switch_over(&mut self, host: &Host) {
        if self.handover.is_busy() {
            return;
        }
        let plan = match &self.cluster {
            Some(Ok(cluster)) => Plan::new(cluster),
            _ => Err("It is not known which node is the primary.".to_owned()),
        };
        self.handover = match plan {
            Ok(plan) => {
                let title = format!("Hand over from {} to {}?", plan.from, plan.to);
                match host.ask(&title, &plan.question(), &["Hand over", "Cancel"]) {
                    Ok(id) => Handover::Asking { id, plan },
                    Err(error) => {
                        Handover::failed(format!("It can't be asked for: {error}."), Some(plan))
                    }
                }
            }
            Err(reason) => Handover::failed(reason, None),
        };
    }

    /// Names the primary that the user was asked about. If another one is it by now, that node refuses.
    fn send(plan: Plan, host: &Host) -> Handover {
        match host.request_service(SERVICE, SWITCHOVER, plan.from.as_bytes()) {
            Ok(id) => Handover::Sent { id, plan },
            Err(error) => Handover::failed(format!("It was not sent: {error}."), Some(plan)),
        }
    }

    /// Returns whether the user wants to switch the primary over.
    fn contents(&self, ui: &mut Ui, cluster: &Cluster) -> bool {
        let events = Panel::bottom("events").resizable(true).default_size(150.0);
        events.show(ui, |ui| self.events(ui, cluster));
        let shown = CentralPanel::default().show(ui, |ui| {
            let area = ScrollArea::both().auto_shrink(false);
            area.show(ui, |ui| self.nodes(ui, cluster)).inner
        });
        shown.inner
    }

    fn nodes(&self, ui: &mut Ui, cluster: &Cluster) -> bool {
        let is_wanted = ui.horizontal(|ui| {
            ui.label(text::summary(cluster));
            let is_possible = !self.handover.is_busy() && cluster.primaries().len() == 1;
            ui.add_enabled(is_possible, Button::new("Switch over…"))
                .clicked()
        });
        if let Some(text) = self.handover.text() {
            ui.label(text);
        }
        diagram::show(ui, cluster, &self.zone);
        for problem in text::problems(cluster) {
            ui.label(problem);
        }
        ui.add_space(8.0);
        apps(ui, cluster);
        is_wanted.inner
    }

    /// The last ones are at the top.
    fn events(&self, ui: &mut Ui, cluster: &Cluster) {
        if cluster.events.is_empty() {
            ui.weak("Nothing has happened since the connection.");
            // Otherwise the panel would shrink to this line.
            ui.allocate_space(ui.available_size());
            return;
        }
        let height = ui.spacing().interact_size.y;
        let area = ScrollArea::both().auto_shrink(false);
        area.show_rows(ui, height, cluster.events.len(), |ui, rows| {
            let events = cluster.events.iter().rev();
            for event in events.skip(rows.start).take(rows.len()) {
                ui.horizontal(|ui| {
                    ui.set_min_height(height);
                    ui.weak(time_text(event.time, &self.zone));
                    ui.strong(&event.node);
                    ui.label(&event.text);
                });
            }
        });
    }
}

/// Which app runs where. Only the nodes that say so now have a column.
fn apps(ui: &mut Ui, cluster: &Cluster) {
    let nodes = cluster.nodes.iter();
    let nodes: Vec<&Node> = nodes
        .filter(|node| node.is_connected() && !node.is_witness())
        .collect();
    let names = nodes.iter().flat_map(|node| &node.apps);
    let names: BTreeSet<&str> = names.map(|app| app.name.as_str()).collect();
    if names.is_empty() {
        ui.weak("There are no apps.");
        return;
    }
    let grid = Grid::new("apps").num_columns(nodes.len() + 1);
    grid.striped(true).min_col_width(COLUMN).show(ui, |ui| {
        ui.strong("App");
        for node in &nodes {
            ui.strong(&node.name);
        }
        ui.end_row();
        for name in names {
            ui.label(name);
            for node in &nodes {
                let app = node.apps.iter().find(|app| app.name == name);
                ui.label(app.map_or_else(|| "–".to_owned(), app_text));
            }
            ui.end_row();
        }
    });
}

fn app_text(app: &App) -> String {
    let App {
        version, status, ..
    } = app;
    match app.instances {
        0 => format!("{version}, {status}"),
        1 => format!("{version}, {status}, 1 instance"),
        count => format!("{version}, {status}, {count} instances"),
    }
}

export_module!(Topology);

#[cfg(test)]
#[path = "panel_tests.rs"]
pub(crate) mod panel_tests;
