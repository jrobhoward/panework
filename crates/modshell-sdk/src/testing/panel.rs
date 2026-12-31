//! A panel, as somebody who uses the module sees it.

use modshell_abi::{FrameIn, UiEvent, button, modifier};

use super::screen::{Screen, Widget};
use super::{FRAME, Harness};
use crate::egui::{Key, Modifiers, Pos2, Rect, Vec2, vec2};
use crate::panel::PanelContext;
use crate::{UiModule, drag};

/// The size of a panel at first, in points.
const SIZE: Vec2 = vec2(800.0, 600.0);
/// Longer than the time within which two clicks count as one double click.
const PAUSE: f64 = 1.0;

/// What the harness keeps for each panel.
pub(super) struct View {
    context: PanelContext,
    size: Vec2,
    screen: Screen,
    drawn: Option<Drawn>,
}

/// What the last frame was drawn with. Without a change, it still counts.
struct Drawn {
    size: Vec2,
    is_focused: bool,
    redraws: u64,
    repaint_at: Option<f64>,
}

impl Default for View {
    fn default() -> Self {
        let context = PanelContext::new();
        context.describe_widgets();
        Self {
            context,
            size: SIZE,
            screen: Screen::default(),
            drawn: None,
        }
    }
}

impl<M: UiModule> Harness<M> {
    fn view(&self, panel_id: &str) -> &View {
        self.views.get(panel_id).expect("the panel is not open")
    }

    /// Draws one frame of a panel, if there is a reason. They are the same as in the shell.
    pub(super) fn draw(&mut self, panel_id: &str, events: Vec<UiEvent>) -> bool {
        let is_focused = self.focus.as_deref() == Some(panel_id);
        let view = self.views.get_mut(panel_id).expect("the panel is not open");
        let redraws = self.shell.redraws();
        let has_events = !events.is_empty();
        let is_current = view.drawn.as_ref().is_some_and(|drawn| {
            drawn.size == view.size
                && drawn.is_focused == is_focused
                && drawn.redraws == redraws
                && drawn.repaint_at.is_none_or(|at| at > self.time)
        });
        if is_current && !has_events {
            return false;
        }
        let input = FrameIn {
            panel_id: panel_id.to_owned(),
            size: view.size.into(),
            pixels_per_point: 1.0,
            time: self.time,
            focused: is_focused,
            dark_mode: true,
            modifiers: if is_focused { self.modifiers } else { 0 },
            max_texture_side: 4096,
            events,
        };
        let (module, host) = (&mut self.module, &self.host);
        let output = view.context.draw(input, |ui| module.ui(panel_id, ui, host));
        // It was for this frame only.
        drag::set(None);
        view.screen = Screen::new(&output);
        let frame = view.context.convert(output);
        let delay = frame.repaint_after_ms;
        #[allow(clippy::cast_precision_loss, reason = "nobody waits for that long")]
        let repaint_at = delay.map(|delay| self.time + delay as f64 / 1000.0);
        // The panels of a module share its state, so the others may look different after this input.
        if has_events {
            self.shell.request_redraw();
        }
        view.drawn = Some(Drawn {
            size: view.size,
            is_focused,
            // What the module has asked for meanwhile counts, but not the input that it has just seen.
            redraws: redraws + u64::from(has_events),
            repaint_at,
        });
        self.shell.check();
        true
    }
}

/// A panel or settings page in a test. [`Harness::panel`] returns it.
///
/// After each step, the harness goes on until the panel comes to rest, or for a second of the panel's time.
#[derive(Debug)]
pub struct TestPanel<'a, M> {
    harness: &'a mut Harness<M>,
    id: String,
}

impl<'a, M: UiModule> TestPanel<'a, M> {
    pub(super) fn new(harness: &'a mut Harness<M>, id: &str) -> Self {
        Self {
            harness,
            id: id.to_owned(),
        }
    }

    fn screen(&self) -> &Screen {
        &self.harness.view(&self.id).screen
    }

    /// Whether this text can be seen in the panel. A part of a longer text is enough.
    #[must_use]
    pub fn shows(&self, text: &str) -> bool {
        self.screen().shows(text)
    }

    /// All texts that can be seen in the panel, one in each line.
    #[must_use]
    pub fn text(&self) -> String {
        self.screen().text()
    }

    /// The widget with this name, which is the whole text on it or next to it. Text that the module has painted itself
    /// counts too, if there is no such widget.
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    #[must_use]
    pub fn widget(&self, name: &str) -> Widget {
        let found = self.screen().find(name);
        found.unwrap_or_else(|problem| {
            panic!(
                "{problem} in the panel {}. It shows:\n{}",
                self.id,
                self.text()
            )
        })
    }

    /// Clicks on the widget with this name. See [`TestPanel::widget`].
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    pub fn click(&mut self, name: &str) {
        let place = self.widget(name).rect.center();
        self.click_at(place);
    }

    /// Clicks at a place in the panel, in points from its corner.
    ///
    /// # Panics
    ///
    /// Panics if the place is outside of the panel.
    pub fn click_at(&mut self, place: Pos2) {
        self.press(place, 1);
    }

    /// Clicks twice on the widget with this name. See [`TestPanel::widget`].
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    pub fn double_click(&mut self, name: &str) {
        let place = self.widget(name).rect.center();
        self.press(place, 2);
    }

    fn press(&mut self, place: Pos2, times: usize) {
        let size = self.harness.view(&self.id).size;
        let panel = Rect::from_min_size(Pos2::ZERO, size);
        assert!(
            panel.contains(place),
            "{place:?} is outside of the panel {}, which has the size {size:?}",
            self.id
        );
        self.harness.time += PAUSE;
        self.step(vec![UiEvent::PointerMoved(place.into())]);
        // As in the shell, it gets the focus with the click.
        self.harness.focus = Some(self.id.clone());
        for _ in 0..times {
            for pressed in [true, false] {
                self.step(vec![UiEvent::PointerButton {
                    pos: place.into(),
                    button: button::PRIMARY,
                    pressed,
                    modifiers: 0,
                }]);
            }
        }
        self.harness.settle();
    }

    /// Types a text, into whatever has the keyboard focus in the panel.
    ///
    /// # Panics
    ///
    /// Panics if the panel does not have the focus. A click gives it to the panel, and so does a command that shows it.
    pub fn type_text(&mut self, text: &str) {
        self.check_focus();
        let events = text.chars().map(|c| UiEvent::Text(c.to_string()));
        self.step(events.collect());
        self.harness.settle();
    }

    /// Presses a key, for example `press_key(Key::A, Modifiers::COMMAND)`.
    ///
    /// The shell keeps some keys for itself, such as those of its menus. The harness does not know them.
    ///
    /// # Panics
    ///
    /// Panics if the panel does not have the focus. A click gives it to the panel, and so does a command that shows it.
    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) {
        self.check_focus();
        let modifiers = bits(modifiers);
        self.harness.modifiers = modifiers;
        for pressed in [true, false] {
            self.step(vec![UiEvent::Key {
                key: key.name().to_owned(),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.harness.modifiers = 0;
        self.harness.settle();
    }

    /// Gives the panel another size, in points. It has 800 x 600 at first.
    pub fn resize(&mut self, size: Vec2) {
        let view = self.harness.views.get_mut(&self.id);
        view.expect("the panel is not open").size = size;
        self.harness.settle();
    }

    fn check_focus(&self) {
        assert!(
            self.harness.focus.as_ref() == Some(&self.id),
            "the panel {} does not have the keyboard focus",
            self.id
        );
    }

    /// Goes on by one frame with this input.
    fn step(&mut self, events: Vec<UiEvent>) {
        self.harness.time += FRAME;
        self.harness.draw(&self.id, events);
        self.harness.deliver();
    }
}

fn bits(modifiers: Modifiers) -> u8 {
    let bits = [
        (modifiers.alt, modifier::ALT),
        (modifiers.ctrl, modifier::CTRL),
        (modifiers.shift, modifier::SHIFT),
        (modifiers.mac_cmd, modifier::MAC_CMD),
        (modifiers.command, modifier::COMMAND),
    ];
    let bits = bits.iter().filter(|(is_held, _)| *is_held);
    bits.fold(0, |all, (_, bit)| all | bit)
}
