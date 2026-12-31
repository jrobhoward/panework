//! Where the values come from, and the page on which the user sets it.

use historian_postgres::Settings as Postgres;
use modshell_sdk::egui::{Button, DragValue, Grid, TextEdit, Ui};
use serde::{Deserialize, Serialize};

use crate::worker::Connection;

/// What is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) origin: Origin,
    /// Kept while the values are calculated.
    pub(crate) postgres: Postgres,
}

/// Where the values come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Origin {
    /// They are made up.
    #[default]
    Calculated,
    Postgres,
}

/// The settings page. Unlike other settings, a connection counts only after a click on its button.
#[derive(Debug, Default)]
pub(crate) struct Page {
    /// What the user has entered so far. `None` if it is the same as the settings.
    draft: Option<Settings>,
}

impl Page {
    /// Draws the page, and returns new settings if they should count from now on.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        settings: &Settings,
        connection: Option<&Connection>,
    ) -> Option<Settings> {
        let mut draft = self.draft.take().unwrap_or_else(|| settings.clone());
        ui.label("Where the values come from");
        let calculated = ui.radio_value(
            &mut draft.origin,
            Origin::Calculated,
            "A made-up plant. Its values are calculated",
        );
        ui.radio_value(&mut draft.origin, Origin::Postgres, "A Postgres database");
        let mut is_wanted = calculated.changed() && settings.origin != Origin::Calculated;
        if draft.origin == Origin::Postgres {
            ui.add_space(8.0);
            fields(ui, &mut draft.postgres);
            ui.add_space(8.0);
            is_wanted |= ui.add(Button::new("Connect")).clicked();
            // Otherwise it says something about another database.
            if draft == *settings {
                ui.label(connection.map_or_else(String::new, ToString::to_string));
            }
        }
        if is_wanted {
            return Some(draft);
        }
        self.draft = (draft != *settings).then_some(draft);
        None
    }
}

fn fields(ui: &mut Ui, postgres: &mut Postgres) {
    Grid::new("postgres").num_columns(2).show(ui, |ui| {
        let text = |ui: &mut Ui, name: &str, value: &mut String, hint: &str| {
            let label = ui.label(name);
            ui.add(TextEdit::singleline(value).hint_text(hint))
                .labelled_by(label.id);
            ui.end_row();
        };
        text(ui, "Server", &mut postgres.host, "localhost");
        let label = ui.label("Port");
        ui.add(DragValue::new(&mut postgres.port).range(1..=u16::MAX))
            .labelled_by(label.id);
        ui.end_row();
        text(ui, "Database", &mut postgres.database, "");
        let hint = "as on this computer";
        text(ui, "User", &mut postgres.user, hint);
    });
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
