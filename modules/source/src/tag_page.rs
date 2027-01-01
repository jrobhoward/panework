//! The page with the properties of the selected tag.

use std::collections::BTreeMap;
use std::mem;

use historian_data::{TAG, Tag, TagList};
use modshell_sdk::SelectionItem;
use modshell_sdk::egui::{Id, Key, TextEdit, Ui};

/// Characters that a unit and a description can have when they are typed.
const UNIT_LENGTH: usize = 40;
const DESCRIPTION_LENGTH: usize = 500;

/// New texts for a tag. `None` leaves one as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) unit: Option<String>,
    pub(crate) description: Option<String>,
}

/// What the page wants the module to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Wish {
    /// To change the tag with this name, and to call [`TagPage::saving`].
    Save(String, Change),
    ShowOptions,
    /// To tell the user something that the page does not show any more.
    Tell(String),
}

/// Whether tags can be changed at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    /// There is nothing to change, since the tags are made up.
    Calculated,
    /// A setting is against it.
    Forbidden,
    Allowed,
}

/// What the user has typed stays with its tag, whatever is selected meanwhile.
#[derive(Debug, Default)]
pub(crate) struct TagPage {
    /// The names of the selected tags.
    selected: Vec<String>,
    /// The tags of the source, or why there are none. `None` until they were asked for.
    tags: Option<Result<TagList, String>>,
    /// The number of the question for them.
    asked: Option<u64>,
    /// Whether they may be different by now.
    is_old: bool,
    /// What was typed and is not on its way yet, by tag.
    typed: BTreeMap<String, Typed>,
    /// What is on its way, with the number of the question and the tag. The oldest comes first.
    saving: Vec<(u64, String, Change)>,
}

#[derive(Debug, Default)]
struct Typed {
    change: Change,
    /// Why it could not be saved. Then the user decides what happens to it.
    problem: Option<String>,
    /// Whether the user was told although another tag was selected.
    is_told: bool,
}

impl Change {
    fn is_empty(&self) -> bool {
        self.unit.is_none() && self.description.is_none()
    }

    /// Adds what the other one has, where this one has nothing.
    fn or(self, other: Self) -> Self {
        Self {
            unit: self.unit.or(other.unit),
            description: self.description.or(other.description),
        }
    }

    /// Spaces at the ends can't be seen, and a unit with one would be another unit.
    fn trimmed(self) -> Self {
        let trim = |text: String| text.trim().to_owned();
        Self {
            unit: self.unit.map(trim),
            description: self.description.map(trim),
        }
    }

    /// Leaves out what the tag has already.
    fn without(self, tag: &Tag) -> Self {
        Self {
            unit: self.unit.filter(|unit| *unit != tag.unit),
            description: self.description.filter(|text| *text != tag.description),
        }
    }

    fn apply(&self, tag: &mut Tag) {
        if let Some(unit) = &self.unit {
            tag.unit.clone_from(unit);
        }
        if let Some(description) = &self.description {
            tag.description.clone_from(description);
        }
    }
}

impl TagPage {
    /// Follows the selection. Returns what was typed for tags that are not selected any more, and what could not be
    /// saved for them. The user may have had no time to read that: a click on another tag first takes the keyboard from
    /// the field, and the database can refuse the text before the button is released.
    pub(crate) fn select(&mut self, items: &[SelectionItem]) -> Vec<Wish> {
        let tags = items.iter().filter(|item| item.kind == TAG);
        let names = tags.filter_map(|item| String::from_utf8(item.data.clone()).ok());
        self.selected = names.collect();
        let left = self
            .typed
            .iter()
            .filter(|(name, typed)| typed.problem.is_none() && !self.selected.contains(name));
        let left: Vec<String> = left.map(|(name, _)| name.clone()).collect();
        let changes = left.into_iter().filter_map(|name| self.take(&name));
        let mut wishes: Vec<Wish> = changes.collect();
        for (name, typed) in &mut self.typed {
            if let Some(problem) = &typed.problem
                && !typed.is_told
                && !self.selected.contains(name)
            {
                typed.is_told = true;
                wishes.push(Wish::Tell(not_saved(name, problem)));
            }
        }
        wishes
    }

    /// Whether the module should ask for the tags now, and call [`TagPage::asked`].
    pub(crate) fn needs_tags(&self) -> bool {
        self.asked.is_none() && (self.tags.is_none() || self.is_old)
    }

    pub(crate) fn asked(&mut self, number: u64) {
        self.asked = Some(number);
        self.is_old = false;
    }

    /// The tags may be different now. Until there are new ones, the page shows the old ones.
    pub(crate) fn expect_others(&mut self) {
        self.is_old = true;
    }

    /// Notes that this is on its way.
    pub(crate) fn saving(&mut self, number: u64, name: String, change: Change) {
        self.saving.push((number, name, change));
    }

    /// Takes an answer if it is for the page. Returns what the user has to know although another tag is selected by
    /// now, and whether a tag has changed.
    pub(crate) fn hear(
        &mut self,
        number: u64,
        answer: &Result<Vec<u8>, String>,
    ) -> Option<Outcome> {
        if self.asked == Some(number) {
            self.asked = None;
            let tags = answer.clone().and_then(|bytes| {
                let tags = <TagList as historian_data::Message>::decode(&bytes);
                tags.map_err(|error| error.to_string())
            });
            self.tags = Some(tags);
            return Some(Outcome::Nothing);
        }
        let place = self
            .saving
            .iter()
            .position(|(asked, ..)| *asked == number)?;
        let (_, name, change) = self.saving.remove(place);
        Some(match answer {
            Ok(_) => {
                if let Some(tag) = self.tag_mut(&name) {
                    change.apply(tag);
                }
                Outcome::Changed
            }
            Err(problem) => self.refused(name, change, problem),
        })
    }

    /// Gives up everything that is on its way, since no answer will come.
    pub(crate) fn interrupt(&mut self, problem: &str) -> Vec<Outcome> {
        self.asked = None;
        self.is_old = true;
        let saving = mem::take(&mut self.saving).into_iter();
        saving
            .map(|(_, name, change)| self.refused(name, change, problem))
            .collect()
    }

    /// Forgets what was typed, since tags can't be changed any more. What is on its way still counts.
    pub(crate) fn give_up(&mut self) {
        self.typed.clear();
    }

    /// Forgets everything but the selection, since the tags come from somewhere else now.
    pub(crate) fn reset(&mut self) {
        *self = Self {
            selected: mem::take(&mut self.selected),
            ..Self::default()
        };
    }

    /// Keeps what was typed, until the user tries again or gives up.
    fn refused(&mut self, name: String, change: Change, problem: &str) -> Outcome {
        let is_told = !self.selected.contains(&name);
        let outcome = if is_told {
            Outcome::Refused(not_saved(&name, problem))
        } else {
            Outcome::Nothing
        };
        let typed = self.typed.entry(name).or_default();
        // What was typed since then counts more.
        typed.change = mem::take(&mut typed.change).or(change);
        typed.problem = Some(problem.to_owned());
        typed.is_told = is_told;
        outcome
    }

    fn tag(&self, name: &str) -> Option<&Tag> {
        let tags = &self.tags.as_ref()?.as_ref().ok()?.tags;
        let place = tags.binary_search_by(|tag| tag.name.as_str().cmp(name));
        tags.get(place.ok()?)
    }

    fn tag_mut(&mut self, name: &str) -> Option<&mut Tag> {
        let tags = &mut self.tags.as_mut()?.as_mut().ok()?.tags;
        let place = tags.binary_search_by(|tag| tag.name.as_str().cmp(name));
        tags.get_mut(place.ok()?)
    }

    /// The tag as it will be once everything is saved that is on its way.
    fn expected(&self, name: &str) -> Option<Tag> {
        let mut tag = self.tag(name)?.clone();
        for (_, _, change) in self.saving.iter().filter(|(_, saving, _)| saving == name) {
            change.apply(&mut tag);
        }
        Some(tag)
    }

    /// Takes what was typed for a tag, if that has to be saved.
    fn take(&mut self, name: &str) -> Option<Wish> {
        let change = self.typed.remove(name)?.change;
        self.finish(name, change)
    }

    fn finish(&self, name: &str, change: Change) -> Option<Wish> {
        let change = change.trimmed();
        let change = match self.expected(name) {
            Some(tag) => change.without(&tag),
            None => change,
        };
        (!change.is_empty()).then(|| Wish::Save(name.to_owned(), change))
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, access: Access) -> Option<Wish> {
        let name = match self.selected.as_slice() {
            [] => {
                ui.weak("No tag is selected.");
                return None;
            }
            [name] => name.clone(),
            several => {
                ui.weak(format!(
                    "{} tags are selected. Only one at a time has its properties here.",
                    several.len()
                ));
                return None;
            }
        };
        ui.strong(&name);
        ui.add_space(8.0);
        let Some(tag) = self.expected(&name) else {
            match &self.tags {
                Some(Ok(_)) if self.asked.is_none() => drop(ui.label("There is no such tag.")),
                Some(Err(problem)) => {
                    ui.label(problem);
                    self.is_old |= ui.button("Try again").clicked();
                }
                _ => drop(ui.label("Loading…")),
            }
            return None;
        };
        if access == Access::Allowed {
            return self.fields(ui, &name, &tag);
        }
        for (title, text) in [("Unit", &tag.unit), ("Description", &tag.description)] {
            ui.weak(title);
            ui.label(if text.is_empty() { "–" } else { text });
            ui.add_space(4.0);
        }
        ui.add_space(4.0);
        if access == Access::Calculated {
            ui.weak("This can't be changed, since the plant is made up.");
            return None;
        }
        ui.weak("This can be changed after it was allowed in the options.");
        let options = ui.button("Options…");
        options.clicked().then_some(Wish::ShowOptions)
    }

    /// The same with fields for it. What was typed is to be saved as soon as its field does not have the keyboard any
    /// more.
    fn fields(&mut self, ui: &mut Ui, name: &str, tag: &Tag) -> Option<Wish> {
        let typed = self.typed.entry(name.to_owned()).or_default();
        let mut left = Change::default();
        let Change { unit, description } = &mut typed.change;
        let texts = [
            ("Unit", UNIT_LENGTH, &tag.unit, unit, &mut left.unit),
            (
                "Description",
                DESCRIPTION_LENGTH,
                &tag.description,
                description,
                &mut left.description,
            ),
        ];
        for (title, length, saved, typed_text, left) in texts {
            let label = ui.label(title);
            let mut text = typed_text.as_ref().unwrap_or(saved).clone();
            // Each tag has fields of its own, or else undoing would bring back the text of another one.
            let id = Id::unique(("property", title, name));
            let field = TextEdit::singleline(&mut text).id(id).char_limit(length);
            let field = ui
                .add(field.desired_width(f32::INFINITY))
                .labelled_by(label.id);
            if field.changed() {
                *typed_text = Some(text);
                // It is tried again once the field is left.
                typed.problem = None;
            }
            if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
                *typed_text = None;
            }
            let is_typing = field.has_focus() && ui.input(|input| input.focused);
            if !is_typing && typed.problem.is_none() {
                *left = typed_text.take();
            }
            ui.add_space(4.0);
        }
        if let Some(problem) = &typed.problem {
            ui.add_space(4.0);
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Not saved: {problem}."),
            );
            let buttons = ui.horizontal(|ui| {
                let again = ui.button("Try again").clicked();
                (again, ui.button("Discard").clicked())
            });
            let (again, discard) = buttons.inner;
            if discard {
                *typed = Typed::default();
            }
            return again.then(|| self.take(name)).flatten();
        }
        if self.saving.iter().any(|(_, saving, _)| saving == name) {
            ui.weak("Saving…");
        }
        self.finish(name, left)
    }
}

fn not_saved(name: &str, problem: &str) -> String {
    format!("The properties of {name} are not saved: {problem}")
}

/// What an answer means for others than the page.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Nothing,
    /// A tag is different now.
    Changed,
    /// The user has to know this, since the page shows something else by now.
    Refused(String),
}

#[cfg(test)]
#[path = "tag_page_tests.rs"]
mod tag_page_tests;
