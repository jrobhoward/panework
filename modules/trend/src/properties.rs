//! The page with the properties of the chart that was used last.

use historian_data::Time;
use modshell_sdk::egui::{Id, Key, TextEdit, Ui};

use crate::chart::{Chart, LATEST};
use crate::time::Clock;

/// What was typed for the selected chart and does not count yet.
#[derive(Debug, Default)]
pub(crate) struct Properties {
    from: Option<String>,
    to: Option<String>,
    /// Why not, although no field has the keyboard.
    problem: Option<&'static str>,
}

impl Properties {
    /// Returns whether the chart shows something else now.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        chart: &mut Chart,
        clock: &Clock,
        now: Time,
    ) -> bool {
        ui.strong(chart.title());
        ui.add_space(8.0);
        let length = chart.length();
        let (from, to) = (chart.setup().from, chart.setup().to);
        let mut is_typing = false;
        for (title, time, typed) in [("Start", from, &mut self.from), ("End", to, &mut self.to)] {
            let label = ui.label(title);
            let shown = clock.text(time, length);
            let mut text = typed.as_ref().unwrap_or(&shown).clone();
            let field = TextEdit::singleline(&mut text).id(Id::unique(("property", title)));
            let field = ui
                .add(field.desired_width(f32::INFINITY))
                .labelled_by(label.id);
            if field.changed() {
                *typed = Some(text).filter(|text| *text != shown);
                self.problem = None;
            }
            if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
                *typed = None;
                self.problem = None;
            }
            is_typing |= field.has_focus() && ui.input(|input| input.focused);
            ui.add_space(4.0);
        }
        let has_changed = !is_typing && self.finish(chart, clock);
        if let Some(problem) = self.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
            ui.add_space(4.0);
        }
        let mut follows = chart.setup().follows;
        let toggled = ui.checkbox(&mut follows, "Move on with the time");
        if toggled
            .on_hover_text("Like \"Now\" in the chart.")
            .changed()
        {
            chart.set_follows(follows, now);
            *self = Self::default();
            return true;
        }
        has_changed
    }

    /// Has the chart show the time range that was typed in, if that is possible. Returns whether it does.
    pub(crate) fn finish(&mut self, chart: &mut Chart, clock: &Clock) -> bool {
        if self.from.is_none() && self.to.is_none() {
            return false;
        }
        match self.range(chart, clock) {
            Ok((from, to)) => {
                chart.set_follows(false, to);
                chart.set_range(from, to);
                *self = Self::default();
                true
            }
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
        }
    }

    /// What the chart should show: the typed times, and for the rest what it has.
    fn range(&self, chart: &Chart, clock: &Clock) -> Result<(Time, Time), &'static str> {
        let read = |typed: &Option<String>, time: Time| match typed {
            Some(text) => clock
                .parse(text, time)
                .ok_or("A time looks like 2026-12-31 14:05:00 or 14:05."),
            None => Ok(time),
        };
        let from = read(&self.from, chart.setup().from)?;
        let to = read(&self.to, chart.setup().to)?;
        if from >= to {
            return Err("The start has to be before the end.");
        }
        if from < 0 || to > LATEST {
            return Err("Charts show times from 1970 to 2286.");
        }
        Ok((from, to))
    }
}

#[cfg(test)]
#[path = "properties_tests.rs"]
mod properties_tests;
