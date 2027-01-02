use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{fmt, mem};

use egui::emath::GuiRounding as _;
use egui::output::IMEOutput;
use egui::{
    Context, CursorIcon, Event, EventFilter, IMEPurpose, Id, InputState, Mesh, OpenUrl, Pos2, Rect,
    RichText, Sense, Shape, TextureId, Ui, UiBuilder, Vec2, pos2,
};
use pw_abi::message::Drag;
use pw_abi::{FrameIn, FrameOut, ImeArea, UiOutput, ime_purpose};
use pw_manifest::Shortcut;
use pw_rules::{is_click, taken_keys};
use tracing::{debug, error, warn};

use crate::frame_times::FrameTimes;
use crate::input::{InputTracker, PanelView, modifier_bits};
use crate::paint::{Textures, cursor_icon};
use crate::{HostError, Module};

/// A frame of a panel that takes longer than this is slow. It is logged, since it holds up the whole shell.
pub const SLOW_FRAME: Duration = Duration::from_millis(8);

/// One panel of a module, shown as an egui widget.
pub struct Panel {
    module: Module,
    panel_id: String,
    input: InputTracker,
    textures: Textures,
    drawn: Option<Drawn>,
    /// Textures that the module needs no more. They are kept until it draws again, since its last meshes
    /// can still use them.
    unused: Vec<u64>,
    /// How many frames the module has drawn.
    frames: u64,
    times: FrameTimes,
    /// Whether the cursor was in a text field when the panel had the keyboard focus last.
    has_text_field: bool,
    /// Where the user wants a menu for a text field.
    text_menu: Option<Pos2>,
    error: Option<HostError>,
}

/// What the module drew last, ready to paint.
struct Drawn {
    /// The shell's frame that showed it last.
    shown_in: u64,
    rect: Rect,
    /// What the module was told, without the events.
    input: FrameIn,
    /// What was dragged over it, and whether the module accepts that.
    drag: Option<Drag>,
    accepts: bool,
    /// [`Module::redraws`] from before it was drawn.
    redraws: u64,
    /// When the module wants to draw again, in egui's time.
    repaint_at: Option<f64>,
    /// Meshes with their clip rectangles, in window coordinates.
    meshes: Vec<(Rect, Arc<Mesh>)>,
    cursor: CursorIcon,
    ime: Option<IMEOutput>,
    /// Shortcuts that the module wants to have as keys.
    taken: Vec<Shortcut>,
}

impl fmt::Debug for Panel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Panel")
            .field("module", &self.module)
            .field("panel_id", &self.panel_id)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.module.remove_panel();
    }
}

impl Panel {
    /// A panel of `module`. Create only one for each panel ID of a module. Drop it only when the module will not
    /// draw that panel again: its next frame would build on textures that are gone.
    #[must_use]
    pub fn new(module: Module, panel_id: impl Into<String>) -> Self {
        module.add_panel();
        Self {
            module,
            panel_id: panel_id.into(),
            input: InputTracker::default(),
            textures: Textures::default(),
            drawn: None,
            unused: Vec::new(),
            frames: 0,
            times: FrameTimes::default(),
            has_text_field: false,
            text_menu: None,
            error: None,
        }
    }

    /// Why the panel stopped working, if it did. It does not recover.
    #[must_use]
    pub fn error(&self) -> Option<&HostError> {
        self.error.as_ref()
    }

    /// How many frames the module has drawn for this panel. A frame of the shell that shows the last one
    /// again does not count.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The time that one in four of the last frames took, or more. Only frames that the module drew count,
    /// with the calls that it made to other modules meanwhile. `None` until there were some.
    #[must_use]
    pub fn frame_time(&self) -> Option<Duration> {
        self.times.upper_quarter()
    }

    /// Where in the window it was shown last. `None` if the module has drawn nothing yet, or has failed.
    #[must_use]
    pub fn rect(&self) -> Option<Rect> {
        self.drawn.as_ref().map(|drawn| drawn.rect)
    }

    /// Whether the cursor is in a text field of the panel. It is still there if something else has the keyboard focus.
    #[must_use]
    pub fn has_text_field(&self) -> bool {
        self.has_text_field
    }

    /// The shortcuts that the panel gets as keys while it has the keyboard focus, as its last frame said.
    #[must_use]
    pub fn taken_keys(&self) -> &[Shortcut] {
        self.drawn.as_ref().map_or(&[], |drawn| &drawn.taken)
    }

    /// The place in the window where the user has clicked with the secondary button, if that was in a text field and the
    /// cursor is in there. The user wants to copy or paste then. Each click is returned once.
    #[must_use]
    pub fn take_text_menu(&mut self) -> Option<Pos2> {
        self.text_menu.take()
    }

    /// Gives the panel the keyboard focus. It has to be shown in this frame or the next one.
    pub fn request_focus(&self, ctx: &Context) {
        ctx.memory_mut(|memory| memory.request_focus(self.id()));
    }

    /// Whether the panel has the keyboard focus.
    #[must_use]
    pub fn has_focus(&self, ctx: &Context) -> bool {
        ctx.memory(|memory| memory.has_focus(self.id()))
    }

    /// Independent of the place in the window, so that a panel can be moved.
    fn id(&self) -> Id {
        Id::unique(("panework panel", self.module.name(), &self.panel_id))
    }

    /// Shows the panel in all the space that is left in `ui`, or the error if the module failed.
    pub fn show(&mut self, ui: &mut Ui) {
        let space = ui.available_rect_before_wrap();
        if self.error.is_none()
            && let Err(error) = self.try_show(ui)
        {
            error!(panel = %self.panel_id, "{error}");
            // The textures may be out of step now, so nothing can be painted from here on.
            self.textures = Textures::default();
            self.drawn = None;
            self.error = Some(error);
        }
        if let Some(error) = &self.error {
            // In the frame in which it fails, the panel has taken the space already.
            ui.scope_builder(UiBuilder::new().max_rect(space), |ui| {
                show_error(ui, &error.to_string());
            });
        }
    }

    fn try_show(&mut self, ui: &mut Ui) -> Result<(), HostError> {
        // Text is blurry unless the panel starts on a whole pixel.
        let rect = ui
            .available_rect_before_wrap()
            .round_to_pixels(ui.pixels_per_point());
        if !rect.is_positive() || !rect.is_finite() {
            return Ok(());
        }
        let id = self.id();
        let response = ui.interact(rect, id, Sense::click_and_drag());
        ui.advance_cursor_after_rect(rect);

        // egui can run several passes for one frame. The module draws in the first one only: it has
        // seen the events by then, and its output must not be thrown away.
        let frame_nr = ui.ctx().cumulative_frame_nr();
        let mut focused = response.has_focus();
        if self.drawn.as_ref().map(|drawn| drawn.shown_in) != Some(frame_nr) {
            let view = PanelView {
                origin: rect.min,
                hovered: response.hovered(),
                focused,
                button_down: ui.input(|input| input.pointer.any_down()),
                touched: ui.input(InputState::any_touches),
            };
            let visible = rect.intersect(ui.clip_rect());
            let is_here =
                |pos| visible.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id());
            // Copied out, since the module must not run inside egui's lock.
            let events: Vec<Event> = ui.input(|input| input.events.clone());
            let input = self.input.collect(&events, view, is_here);
            if input.pressed && !focused {
                response.request_focus();
                focused = true;
            }
            let frame_in = self.frame_in(ui, rect, focused, input.events);
            // Also true while the pointer drags something out of another panel.
            let pointer = ui.input(|input| input.pointer.latest_pos());
            let pointer = pointer.filter(|_| response.contains_pointer());
            let pointer = pointer.map(|pos| (pos - rect.min).into());
            let registry = self.module.registry().map(|(registry, _)| registry);
            let drags = registry.as_ref().map(|registry| &registry.drags);
            let drag = drags.and_then(|drags| drags.at(&self.panel_id, pointer));
            let drag_pos = drag.as_ref().map(|drag| drag.pos);
            if !self.reuse(ui.ctx(), rect, frame_nr, &frame_in, &drag) {
                self.draw(ui.ctx(), rect, frame_nr, frame_in, drag)?;
            }
            if let (Some(drags), Some(pos), Some(drawn)) = (drags, drag_pos, &self.drawn) {
                drags.report(&self.panel_id, pos, drawn.accepts);
            }
            // The click has moved the cursor to another field already, or out of the one where it was.
            if response.secondary_clicked()
                && let Some(drawn) = &self.drawn
                && drawn.cursor == CursorIcon::Text
                && drawn.ime.is_some()
            {
                self.text_menu = response.interact_pointer_pos();
            }
        }

        if focused {
            // Keys such as Tab and the arrows belong to the module, not to the shell's focus.
            let filter = EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
        if let Some(drawn) = &self.drawn {
            let bounds = rect.intersect(ui.clip_rect());
            for (clip_rect, mesh) in &drawn.meshes {
                ui.painter()
                    .with_clip_rect(clip_rect.intersect(bounds))
                    .add(Shape::Mesh(Arc::clone(mesh)));
            }
            ui.output_mut(|output| {
                if response.hovered() || response.dragged() {
                    output.cursor_icon = drawn.cursor;
                }
                if focused && drawn.ime.is_some() {
                    output.ime = drawn.ime;
                }
            });
        }
        Ok(())
    }

    /// Shows what the module drew last once more, if it would not draw anything else now. A reason that is
    /// missing here leaves old content on the screen.
    fn reuse(
        &mut self,
        ctx: &Context,
        rect: Rect,
        frame_nr: u64,
        now: &FrameIn,
        drag: &Option<Drag>,
    ) -> bool {
        let Some(drawn) = &mut self.drawn else {
            return false;
        };
        let remaining = drawn.repaint_at.map(|at| at - now.time);
        // The events are part of this. Those of the last frame were taken out.
        let same_input = drawn.input
            == FrameIn {
                time: drawn.input.time,
                ..now.clone()
            };
        let reuse = same_input
            && drawn.drag == *drag
            && drawn.rect == rect
            // Otherwise it was hidden, and has missed what the pointer did.
            && frame_nr == drawn.shown_in + 1
            && drawn.redraws == self.module.redraws()
            && remaining.is_none_or(|remaining| remaining > 0.0);
        if reuse {
            drawn.show_again(frame_nr);
            // This frame of the shell can have used up the request from before.
            if let Some(remaining) = remaining {
                let remaining = Duration::try_from_secs_f64(remaining);
                ctx.request_repaint_after(remaining.unwrap_or(Duration::MAX));
            }
        }
        reuse
    }

    /// Lets the module draw.
    fn draw(
        &mut self,
        ctx: &Context,
        rect: Rect,
        frame_nr: u64,
        mut input: FrameIn,
        drag: Option<Drag>,
    ) -> Result<(), HostError> {
        let start = Instant::now();
        // Before the call, since the module can ask for a redraw meanwhile.
        let mut redraws = self.module.redraws();
        let (frame, accepts, canvases) = self.call_module(&input, &drag)?;
        self.frames += 1;
        // Panels of a module share its state, so the others may look different after this input.
        let has_input = !input.events.is_empty() || drag.is_some();
        if has_input && self.module.has_other_panels() {
            let before = self.module.request_redraw();
            if before == redraws {
                // Not meant for this panel.
                redraws += 1;
            }
        }
        input.events.clear();
        self.textures.set_canvases(canvases);
        let mut drawn = self.prepare(ctx, rect, frame_nr, redraws, input, frame)?;
        drawn.drag = drag;
        drawn.accepts = accepts;
        if drawn.input.focused {
            self.has_text_field = drawn.ime.is_some();
        }
        self.drawn = Some(drawn);
        let elapsed = start.elapsed();
        self.times.add(elapsed);
        if elapsed > SLOW_FRAME {
            warn!(module = self.module.name(), panel = %self.panel_id, ?elapsed, "slow frame");
        }
        Ok(())
    }

    /// Has the module draw. Also returns whether it accepts what is dragged over the panel, and the canvases
    /// that it drew into.
    fn call_module(
        &self,
        input: &FrameIn,
        drag: &Option<Drag>,
    ) -> Result<(FrameOut, bool, HashMap<u64, TextureId>), HostError> {
        let Some((registry, index)) = self.module.registry() else {
            return Ok((self.module.frame(input)?, false, HashMap::new()));
        };
        if let Some(drag) = drag
            && let Err(error) = self.module.drag(drag)
        {
            // If it failed, the frame says so too.
            debug!(panel = %self.panel_id, "was not told about a drag: {error}");
        }
        registry.drags.set_drawing(Some((index, &self.panel_id)));
        let was_clicked = input.events.iter().any(is_click) || self.input.is_touched();
        registry.was_clicked.set(was_clicked);
        let frame = self.module.frame(input);
        let accepts = registry.drags.accepts();
        registry.drags.set_drawing(None);
        let canvases = registry
            .canvases
            .finish(index, &self.panel_id, frame.is_err());
        Ok((frame?, accepts, canvases))
    }

    fn frame_in(
        &self,
        ui: &Ui,
        rect: Rect,
        focused: bool,
        events: Vec<pw_abi::UiEvent>,
    ) -> FrameIn {
        let dark_mode = ui.visuals().dark_mode;
        let pixels_per_point = ui.pixels_per_point();
        ui.input(|input| FrameIn {
            panel_id: self.panel_id.clone(),
            size: rect.size().into(),
            pixels_per_point,
            time: input.time,
            focused: focused && input.focused,
            dark_mode,
            modifiers: modifier_bits(input.modifiers),
            max_texture_side: u32::try_from(input.max_texture_side).unwrap_or(u32::MAX),
            events,
        })
    }

    /// Checks what the module drew, updates the textures and carries out its requests.
    fn prepare(
        &mut self,
        ctx: &Context,
        rect: Rect,
        frame_nr: u64,
        redraws: u64,
        input: FrameIn,
        frame: FrameOut,
    ) -> Result<Drawn, HostError> {
        self.textures.free(&mem::take(&mut self.unused));
        let offset = rect.min.to_vec2();
        for patch in &frame.textures_set {
            self.textures
                .apply(ctx, patch)
                .map_err(|error| self.module.error(error))?;
        }
        let mut meshes = Vec::with_capacity(frame.primitives.len());
        for primitive in &frame.primitives {
            let mesh = self
                .textures
                .mesh(primitive, offset)
                .map_err(|error| self.module.error(error))?;
            meshes.extend(mesh);
        }
        self.unused = frame.textures_free;

        let Outputs { text, url, keys } = Outputs::last_of_each(frame.outputs);
        if let Some(text) = text {
            ctx.copy_text(text);
        }
        if let Some(url) = url {
            if is_web_address(&url) {
                ctx.open_url(OpenUrl::new_tab(url));
            } else {
                warn!(module = self.module.name(), url, "refused to open address");
            }
        }
        let repaint_after = frame.repaint_after_ms.map(Duration::from_millis);
        if let Some(delay) = repaint_after {
            ctx.request_repaint_after(delay);
        }
        Ok(Drawn {
            shown_in: frame_nr,
            rect,
            redraws,
            repaint_at: repaint_after.map(|delay| input.time + delay.as_secs_f64()),
            input,
            drag: None,
            accepts: false,
            meshes,
            cursor: cursor_icon(frame.cursor),
            ime: frame.ime.and_then(|area| ime_output(area, offset)),
            taken: taken_keys(&keys),
        })
    }
}

impl Drawn {
    /// Notes that it is shown in another frame of the shell.
    fn show_again(&mut self, frame_nr: u64) {
        self.shown_in = frame_nr;
        // The module wanted that once. Otherwise nobody could go on typing with an input method.
        if let Some(ime) = &mut self.ime {
            ime.should_interrupt_composition = false;
        }
    }
}

/// What a panel asked for in one frame.
#[derive(Debug, Default, PartialEq, Eq)]
struct Outputs {
    text: Option<String>,
    url: Option<String>,
    keys: Vec<String>,
}

impl Outputs {
    /// Only the last one of each kind counts, so that a module can't open a hundred pages at once.
    fn last_of_each(outputs: Vec<UiOutput>) -> Self {
        let mut last = Self::default();
        for output in outputs {
            match output {
                UiOutput::CopyText(text) => last.text = Some(text),
                UiOutput::OpenUrl(url) => last.url = Some(url),
                UiOutput::TakeKeys(keys) => last.keys = keys,
            }
        }
        last
    }
}

fn show_error(ui: &mut Ui, message: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        ui.label(RichText::new("This panel stopped working").heading());
        ui.label(message);
        ui.label("The rest of the shell is not affected. Restart it to try again.");
    });
}

/// The system may open other addresses with any program, so only these are passed on.
#[must_use]
pub fn is_web_address(url: &str) -> bool {
    let scheme = url.split_once(':').map(|(scheme, _)| scheme);
    scheme.is_some_and(|scheme| {
        ["http", "https", "mailto"]
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    })
}

fn ime_output(area: ImeArea, offset: Vec2) -> Option<IMEOutput> {
    let rect = |[min_x, min_y, max_x, max_y]: [f32; 4]| {
        let rect = Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y)).translate(offset);
        rect.is_finite().then_some(rect)
    };
    Some(IMEOutput {
        purpose: match area.purpose {
            ime_purpose::PASSWORD => IMEPurpose::Password,
            ime_purpose::TERMINAL => IMEPurpose::Terminal,
            _ => IMEPurpose::Normal,
        },
        rect: rect(area.rect)?,
        cursor_rect: rect(area.cursor_rect)?,
        should_interrupt_composition: area.interrupt,
    })
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
