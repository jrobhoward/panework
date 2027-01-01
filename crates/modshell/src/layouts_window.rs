use egui::{Button, ComboBox, Context, Grid, Id, Key, Modal, RichText, ScrollArea, TextEdit, Ui};

use crate::layouts::Layouts;

/// Width of the window, in points.
const WIDTH: f32 = 380.0;
/// Largest height of the list, in points.
const HEIGHT: f32 = 200.0;
/// Most characters of a new name.
const NAME_LENGTH: usize = 40;
/// Stands for starting without a saved layout.
const AS_LEFT: &str = "The last arrangement";

/// What the user wants.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// Saves what is there now under this name, also if there is one with this name already.
    Save(String),
    Use(String),
    Delete(String),
    /// `None` for the last arrangement.
    StartWith(Option<String>),
    Close,
}

/// Saves the layout under a name, and lists those that there are. While this is shown, nothing else can be used.
#[derive(Debug)]
pub(crate) struct LayoutsWindow {
    name: String,
    /// The one that is deleted after another click.
    to_delete: Option<String>,
    /// What happened to the last wish.
    pub(crate) result: Option<Result<String, String>>,
    /// Whether it was shown before.
    shown: bool,
}

impl LayoutsWindow {
    /// Offers the name of the layout that was used last, for saving it again.
    pub(crate) fn new(layouts: &Layouts) -> Self {
        Self {
            name: layouts.last().unwrap_or_default().to_owned(),
            to_delete: None,
            result: None,
            shown: false,
        }
    }

    /// Call it in every frame until the user wants to use a layout, or to close this.
    pub(crate) fn show(&mut self, ctx: &Context, layouts: &Layouts) -> Option<Wanted> {
        let modal = Modal::new(Id::unique("modshell layouts"));
        let response = modal.show(ctx, |ui| {
            ui.set_width(WIDTH);
            self.contents(ui, layouts)
        });
        self.shown = true;
        // Escape, or a click beside it.
        let closed = response.should_close().then_some(Wanted::Close);
        response.inner.or(closed)
    }

    fn contents(&mut self, ui: &mut Ui, layouts: &Layouts) -> Option<Wanted> {
        ui.label(RichText::new("Layouts").heading());
        ui.label(
            "A layout says which panels are open, where they are, and how large the window is.",
        );
        ui.add_space(8.0);
        let mut wanted = self.show_name(ui, layouts);
        match &self.result {
            Some(Ok(text)) => _ = ui.weak(text),
            Some(Err(problem)) => _ = ui.colored_label(ui.visuals().error_fg_color, problem),
            None => {}
        }
        if layouts.names().next().is_some() {
            ui.separator();
            wanted = self.list(ui, layouts).or(wanted);
            ui.separator();
            wanted = choose_start(ui, layouts).or(wanted);
        }
        ui.add_space(8.0);
        if ui.button("Close").clicked() {
            wanted = Some(Wanted::Close);
        }
        wanted
    }

    /// The name for what is there now.
    fn show_name(&mut self, ui: &mut Ui, layouts: &Layouts) -> Option<Wanted> {
        ui.horizontal(|ui| {
            let field = TextEdit::singleline(&mut self.name)
                .hint_text("Name")
                .char_limit(NAME_LENGTH);
            let field = ui.add(field);
            if !self.shown {
                // Also takes the keyboard from the panel below.
                field.request_focus();
            }
            if field.changed() {
                self.result = None;
            }
            let name = self.name.trim();
            let title = if layouts.get(name).is_some() {
                "Replace"
            } else {
                "Save"
            };
            let save = ui.add_enabled(!name.is_empty(), Button::new(title));
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let save = save.clicked() || (enter && !name.is_empty());
            save.then(|| Wanted::Save(name.to_owned()))
        })
        .inner
    }

    fn list(&mut self, ui: &mut Ui, layouts: &Layouts) -> Option<Wanted> {
        let mut wanted = None;
        let list = ScrollArea::vertical().max_height(HEIGHT);
        list.show(ui, |ui| {
            Grid::new("layouts").num_columns(3).show(ui, |ui| {
                for name in layouts.names() {
                    ui.label(name);
                    if ui.button("Use").clicked() {
                        wanted = Some(Wanted::Use(name.to_owned()));
                    }
                    let is_sure = self.to_delete.as_deref() == Some(name);
                    let title = if is_sure { "Really delete" } else { "Delete" };
                    if ui.button(title).clicked() {
                        if is_sure {
                            self.to_delete = None;
                            wanted = Some(Wanted::Delete(name.to_owned()));
                        } else {
                            self.to_delete = Some(name.to_owned());
                        }
                    }
                    ui.end_row();
                }
            });
        });
        wanted
    }
}

/// What the program starts with.
fn choose_start(ui: &mut Ui, layouts: &Layouts) -> Option<Wanted> {
    let before = layouts.start();
    let mut start = before;
    ui.horizontal(|ui| {
        ui.label("Start the program with");
        let list = ComboBox::from_id_salt("start").selected_text(before.unwrap_or(AS_LEFT));
        list.show_ui(ui, |ui| {
            ui.selectable_value(&mut start, None, AS_LEFT);
            for name in layouts.names() {
                ui.selectable_value(&mut start, Some(name), name);
            }
        });
    });
    (start != before).then(|| Wanted::StartWith(start.map(str::to_owned)))
}
