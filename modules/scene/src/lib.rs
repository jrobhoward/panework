//! Draws a thousand cubes with wgpu, in a part of its panel. The shell can use another version of wgpu.
//!
//! Drag to turn them. egui content is drawn above and below them.

mod cubes;

use modshell_sdk::egui::{Align2, CentralPanel, Color32, FontId, Sense, Ui, UiBuilder, Vec2, vec2};
use modshell_sdk::{CallError, Host, UiModule, export_module};

use crate::cubes::Cubes;

/// Radians for each point that the pointer is dragged.
const DRAG_SPEED: f32 = 0.01;
/// Radians per second.
const TURN_SPEED: f32 = 0.5;

#[derive(Default)]
struct Scene {
    cubes: Option<Cubes>,
    /// Around the vertical axis, and up or down.
    angles: Vec2,
    turning: bool,
}

impl UiModule for Scene {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, host: &Host) {
        CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.turning, "Turn");
                ui.label("Or drag the cubes.");
            });
            if let Err(error) = self.scene(ui, host) {
                ui.label(format!("The cubes can't be drawn: {error}."));
                ui.label("The shell has to run on macOS, on Windows with Direct3D 12, or on Linux with Vulkan 1.3.");
                ui.label("It can't be started with `--renderer opengl`.");
            }
        });
    }
}

impl Scene {
    fn scene(&mut self, ui: &mut Ui, host: &Host) -> Result<(), CallError> {
        let size = ui.available_size().max(vec2(1.0, 1.0));
        let canvas = host.canvas(ui, "cubes", size)?;
        let (rect, response) = ui.allocate_exact_size(size, Sense::drag());
        self.angles += response.drag_delta() * DRAG_SPEED;
        if self.turning {
            self.angles.x += TURN_SPEED * ui.input(|input| input.stable_dt.min(0.1));
            ui.ctx().request_repaint();
        }
        self.angles.y = self.angles.y.clamp(-1.5, 1.5);
        let cubes = self.cubes.get_or_insert_with(|| Cubes::new(&canvas));
        cubes.draw(&canvas, self.angles.into());

        let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
        ui.image((canvas.texture_id(), size));
        ui.painter().text(
            rect.left_top() + vec2(8.0, 8.0),
            Align2::LEFT_TOP,
            "1000 cubes. This text is egui's.",
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        Ok(())
    }
}

export_module!(Scene);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
