//! Which cluster it is, and the page on which the user sets it.

use cluster_data::{Cluster, Link, Node};
use modshell_sdk::egui::{Button, Grid, TextEdit, Ui};
use serde::{Deserialize, Serialize};

use crate::contacts;

/// What is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) enabled: bool,
    /// Path of the contacts file. Empty for the usual one.
    pub(crate) contacts: String,
}

/// The settings page. They count only after a click on the button.
#[derive(Debug, Default)]
pub(crate) struct Page {
    /// What the user has entered so far. `None` if it is the same as the settings.
    draft: Option<Settings>,
}

impl Page {
    /// Draws the page, and returns what the user has chosen, once that should count.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        settings: &Settings,
        cluster: &Cluster,
    ) -> Option<Settings> {
        let mut draft = self.draft.take().unwrap_or_else(|| settings.clone());
        let is_on = ui.checkbox(&mut draft.enabled, "Watch a cluster of bulkhead");
        let mut is_wanted = is_on.changed() && settings.enabled && !draft.enabled;
        if draft.enabled {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = ui.label("Contacts");
                let hint = contacts::default_path();
                let hint = hint.map(|path| path.display().to_string());
                let field = TextEdit::singleline(&mut draft.contacts)
                    .hint_text(hint.unwrap_or_default())
                    .desired_width(f32::INFINITY);
                ui.add(field).labelled_by(label.id);
            });
            ui.label(
                "This is the file of \"bulkhead shell\". It names the nodes, their public keys, and the file with the \
                 private key of an operator.",
            );
            ui.label(
                "Whoever has that key can also stop, replace and remove the apps of the cluster. bulkhead has no keys \
                 that may only look. This program reads the key where it is, and keeps no copy.",
            );
            ui.add_space(8.0);
            is_wanted |= ui.add(Button::new("Connect")).clicked();
            // Otherwise it says something about another cluster.
            if draft == *settings {
                ui.add_space(8.0);
                connections(ui, cluster);
            }
        }
        if is_wanted {
            return Some(draft);
        }
        self.draft = (draft != *settings).then_some(draft);
        None
    }
}

fn connections(ui: &mut Ui, cluster: &Cluster) {
    if let Some(problem) = &cluster.problem {
        ui.label(problem);
    }
    Grid::new("nodes").num_columns(2).show(ui, |ui| {
        for node in &cluster.nodes {
            ui.label(&node.name);
            ui.label(connection(node));
            ui.end_row();
        }
    });
}

fn connection(node: &Node) -> String {
    match (&node.link, &node.problem) {
        (Link::Connecting, _) => "Connecting…".to_owned(),
        (Link::Connected, None) => "Connected".to_owned(),
        (Link::Connected, Some(problem)) => format!("Connected, but {problem}"),
        (Link::Lost { reason, .. }, _) => format!("No connection: {reason}"),
    }
}
