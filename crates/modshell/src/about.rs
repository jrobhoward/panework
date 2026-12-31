use std::path::Path;

use egui::{
    ColorImage, Context, Id, Image, Modal, RichText, ScrollArea, TextureHandle, TextureOptions, Ui,
    vec2,
};
use modshell_host::Catalogue;

use crate::program::Program;

/// Width of the text, in points.
const WIDTH: f32 = 380.0;
/// Size of the icon, in points.
const ICON: f32 = 64.0;
/// Largest height of the text about the program, and of the list of modules, in points.
const HEIGHT: f32 = 160.0;

/// Says what the program is, and which modules it has. While this is shown, nothing else can be used.
pub(crate) struct About {
    icon: Option<TextureHandle>,
    /// Whether it was shown before.
    shown: bool,
}

impl About {
    pub(crate) fn new(ctx: &Context, program: &Program) -> Self {
        let icon = program.icon.as_ref().and_then(|icon| {
            let size = [
                usize::try_from(icon.width).ok()?,
                usize::try_from(icon.height).ok()?,
            ];
            let image = ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
            Some(ctx.load_texture("program icon", image, TextureOptions::LINEAR))
        });
        Self { icon, shown: false }
    }

    /// Call it in every frame. `state` is where the user's data is kept. Returns whether the user has closed it.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        program: &Program,
        catalogue: &Catalogue,
        state: Option<&Path>,
    ) -> bool {
        let modal = Modal::new(Id::unique("modshell about"));
        let response = modal.show(ctx, |ui| {
            ui.set_width(WIDTH);
            self.contents(ui, program);
            details(ui, catalogue, state);
            ui.add_space(8.0);
            let close = ui.button("Close");
            if !self.shown {
                // Also takes the keyboard from the panel below.
                close.request_focus();
            }
            close.clicked()
        });
        self.shown = true;
        // Escape, or a click beside it.
        response.inner || response.should_close()
    }

    fn contents(&self, ui: &mut Ui, program: &Program) {
        ui.horizontal(|ui| {
            if let Some(icon) = &self.icon {
                ui.add(Image::new(icon).fit_to_exact_size(vec2(ICON, ICON)));
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(&program.name).heading());
                if let Some(version) = &program.version {
                    ui.label(format!("Version {version}"));
                }
            });
        });
        if let Some(about) = &program.about {
            ui.add_space(4.0);
            let text = ScrollArea::vertical().id_salt("about").max_height(HEIGHT);
            text.show(ui, |ui| ui.label(about));
        }
    }
}

/// What helps to find out why something does not work.
fn details(ui: &mut Ui, catalogue: &Catalogue, state: Option<&Path>) {
    ui.separator();
    let list = ScrollArea::vertical().id_salt("modules").max_height(HEIGHT);
    list.show(ui, |ui| {
        ui.weak("Modules");
        for manifest in catalogue.manifests() {
            ui.label(format!("{} {}", manifest.id, manifest.version));
        }
        if catalogue.manifests().next().is_none() {
            ui.label("None");
        }
        if let Some(state) = state {
            ui.add_space(4.0);
            ui.weak("Data is kept in");
            ui.label(state.display().to_string());
        }
        ui.add_space(4.0);
        ui.weak(concat!("Built on modshell ", env!("CARGO_PKG_VERSION")));
    });
}
