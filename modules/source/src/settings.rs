//! Where the values come from, and the page on which the user sets it.

use std::mem;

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
#[derive(Default)]
pub(crate) struct Page {
    /// What the user has entered so far. `None` if it is the same as the settings.
    draft: Option<Settings>,
    /// Never saved with the settings, since those are not encrypted.
    password: String,
}

/// What should count from now on.
pub(crate) struct Choice {
    pub(crate) settings: Settings,
    /// `None` if the user has not entered one.
    pub(crate) password: Option<String>,
}

impl Page {
    /// Draws the page, and returns what the user has chosen, once that should count.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        settings: &Settings,
        connection: Option<&Connection>,
    ) -> Option<Choice> {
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
            fields(ui, &mut draft.postgres, &mut self.password);
            if !draft.postgres.encrypted && !draft.postgres.is_local() {
                ui.label("Without encryption, others in the network can read the values, and may get hold of the password.");
            }
            ui.add_space(8.0);
            is_wanted |= ui.add(Button::new("Connect")).clicked();
            // Otherwise it says something about another database.
            if draft == *settings {
                ui.label(connection.map_or_else(String::new, ToString::to_string));
            }
        }
        if is_wanted {
            let password = mem::take(&mut self.password);
            return Some(Choice {
                settings: draft,
                password: Some(password).filter(|password| !password.is_empty()),
            });
        }
        self.draft = (draft != *settings).then_some(draft);
        None
    }
}

fn fields(ui: &mut Ui, postgres: &mut Postgres, password: &mut String) {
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
        let label = ui.label("Password");
        let field = TextEdit::singleline(password).password(true);
        ui.add(field.hint_text("only if it is new"))
            .labelled_by(label.id)
            .on_hover_text("It is kept in the keychain of the system.");
        ui.end_row();
        // Nobody else can listen at a socket.
        if !postgres.is_socket() {
            ui.label("");
            ui.checkbox(&mut postgres.encrypted, "Encrypted")
                .on_hover_text("Only if the server has a valid certificate for its name.");
            ui.end_row();
            if postgres.encrypted {
                let hint = "a PEM file, or those of the system";
                text(ui, "Certificates", &mut postgres.certificates, hint);
            }
        }
    });
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;
