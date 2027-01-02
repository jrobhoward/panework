//! A panel, as somebody who uses the module sees it.

use std::time::Duration;

use pw_abi::message::Drag;
use pw_abi::{
    FrameIn, UiEvent, UiOutput, button, modifier, scroll_source, scroll_unit, touch_phase,
};
use pw_rules::{Drawing, is_click, taken_keys};

use super::screen::{Screen, Widget};
use super::{FRAME, Harness};
use crate::egui::{Key, Modifiers, Pos2, Rect, Vec2, vec2};
use crate::panel::PanelContext;
use crate::{SaveError, SelectionItem, StandardCommand, UiModule, drag};

/// The size of a panel at first, in points.
const SIZE: Vec2 = vec2(800.0, 600.0);
/// Longer than the time within which two clicks count as one double click.
const PAUSE: f64 = 1.0;
/// How many frames the pointer needs from one place to another.
const DRAG_FRAMES: u8 = 10;
/// How far two fingers are apart at most, in points.
const PINCH: f32 = 200.0;
/// Longer than egui waits before a touch is a long one.
const LONG_TOUCH: Duration = Duration::from_secs(1);

/// What the harness keeps for each panel.
pub(super) struct View {
    /// Closed panels are not drawn, but remember what they were like.
    pub(super) is_open: bool,
    context: PanelContext,
    size: Vec2,
    screen: Screen,
    drawn: Option<Drawn>,
    /// How often the module has drawn it.
    frames: u64,
    /// Whether there is a finger on it.
    is_touched: bool,
}

/// What the last frame was drawn with. Without a change, it still counts.
struct Drawn {
    size: Vec2,
    is_focused: bool,
    redraws: u64,
    repaint_at: Option<f64>,
    drag: Option<Drag>,
    /// The shortcuts that the panel takes from the shell.
    taken: Vec<String>,
}

impl Default for View {
    fn default() -> Self {
        let context = PanelContext::new();
        context.describe_widgets();
        Self {
            is_open: true,
            context,
            size: SIZE,
            screen: Screen::default(),
            drawn: None,
            frames: 0,
            is_touched: false,
        }
    }
}

impl View {
    /// Shows the panel, if it was closed. The shell does not reuse what was drawn before that.
    pub(super) fn open(&mut self) {
        if !self.is_open {
            self.is_open = true;
            self.drawn = None;
        }
    }
}

impl<M: UiModule> Harness<M> {
    fn view(&self, panel_id: &str) -> &View {
        self.views.get(panel_id).expect("the panel is not open")
    }

    /// Draws one frame of a panel, if there is a reason. They are the same as in the shell.
    pub(super) fn draw(&mut self, panel_id: &str, events: Vec<UiEvent>) -> bool {
        self.draw_with(panel_id, events, None)
    }

    /// Like [`Harness::draw`], while something is dragged over the panel.
    fn draw_with(&mut self, panel_id: &str, events: Vec<UiEvent>, drag: Option<Drag>) -> bool {
        // A menu takes the focus, and gives it back.
        let has_menu = self.shell.context_menus.get().is_some();
        let is_focused = self.focus.as_deref() == Some(panel_id) && !has_menu;
        let view = self.views.get_mut(panel_id).expect("the panel is not open");
        let redraws = self.shell.redraws();
        let has_events = !events.is_empty();
        let has_input = has_events || drag.is_some();
        let is_current = view.drawn.as_ref().is_some_and(|drawn| {
            drawn.size == view.size
                && drawn.is_focused == is_focused
                && drawn.redraws == redraws
                && drawn.drag == drag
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
        let drawing = Drawing {
            panel_id: panel_id.to_owned(),
            was_clicked: input.events.iter().any(is_click) || view.is_touched,
        };
        let (module, host) = (&mut self.module, &self.host);
        drag::set(drag.clone());
        self.shell.accepts.set(false);
        self.shell.drawing.replace(Some(drawing));
        let output = view.context.draw(input, |ui| module.ui(panel_id, ui, host));
        self.shell.drawing.replace(None);
        // It was for this frame only.
        drag::set(None);
        view.screen = Screen::new(&output);
        let frame = view.context.convert(output);
        let taken = frame.outputs.iter().filter_map(|output| match output {
            UiOutput::TakeKeys(keys) => Some(keys),
            _ => None,
        });
        let taken = taken_keys(&taken.flatten().cloned().collect::<Vec<_>>());
        let delay = frame.repaint_after_ms;
        #[allow(clippy::cast_precision_loss, reason = "nobody waits for that long")]
        let repaint_at = delay.map(|delay| self.time + delay as f64 / 1000.0);
        // The panels of a module share its state, so the others may look different after this input.
        if has_input {
            self.shell.request_redraw();
        }
        view.frames += 1;
        view.drawn = Some(Drawn {
            size: view.size,
            is_focused,
            // What the module has asked for meanwhile counts, but not the input that it has just seen.
            redraws: redraws + u64::from(has_input),
            repaint_at,
            drag,
            taken: taken.iter().map(ToString::to_string).collect(),
        });
        self.shell.check();
        true
    }
}

impl<M: UiModule> Harness<M> {
    /// Draws one frame of a panel while these items are over it. Returns whether the module accepts them.
    fn drag_over(
        &mut self,
        panel_id: &str,
        events: Vec<UiEvent>,
        place: Pos2,
        items: &[SelectionItem],
        dropped: Option<Vec<SelectionItem>>,
    ) -> bool {
        let mut kinds: Vec<String> = items.iter().map(|item| item.kind.clone()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let drag = Drag {
            pos: place.into(),
            kinds,
            dropped,
        };
        self.time += FRAME;
        self.draw_with(panel_id, events, Some(drag));
        let accepts = self.shell.accepts.get();
        self.deliver();
        accepts
    }
}

/// A panel or page in a test. [`Harness::panel`] returns it.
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

    /// Draws the panel once more without a reason, and checks that it shows the same as before.
    ///
    /// Otherwise the user would see something old, until something else happens. The module has to call
    /// `request_repaint` of egui or [`Waker::wake`](crate::Waker::wake) after the last change. This compares texts and
    /// what is known of widgets, but neither lines nor colours.
    ///
    /// # Panics
    ///
    /// Panics if the panel shows something else now.
    pub fn check_current(&mut self) {
        let before = self.screen().clone();
        let view = self.harness.views.get_mut(&self.id);
        view.expect("the panel is not open").drawn = None;
        self.harness.time += FRAME;
        self.harness.draw(&self.id, Vec::new());
        let after = self.screen();
        assert!(
            before.shows_the_same(after),
            "the panel {} has shown something old:\n{}\n\nNow it shows:\n{}",
            self.id,
            before.text(),
            after.text()
        );
    }

    /// How many frames the module has drawn for this panel. The number stays the same while nothing happens, unless
    /// the module asks for a new frame all the time.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.harness.view(&self.id).frames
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
        self.press(place, button::PRIMARY, 1);
    }

    /// Clicks on the widget with this name, with the other button of the mouse. See [`TestPanel::widget`].
    ///
    /// If the module then asks for a menu with [`Host::show_context_menu`](crate::Host::show_context_menu), the
    /// commands are in [`Harness::menu`].
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    pub fn right_click(&mut self, name: &str) {
        let place = self.widget(name).rect.center();
        self.right_click_at(place);
    }

    /// Clicks with the other button of the mouse at a place in the panel, in points from its corner.
    ///
    /// # Panics
    ///
    /// Panics if the place is outside of the panel.
    pub fn right_click_at(&mut self, place: Pos2) {
        self.press(place, button::SECONDARY, 1);
    }

    /// Clicks twice on the widget with this name. See [`TestPanel::widget`].
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    pub fn double_click(&mut self, name: &str) {
        let place = self.widget(name).rect.center();
        self.press(place, button::PRIMARY, 2);
    }

    fn press(&mut self, place: Pos2, button: u8, times: usize) {
        self.harness.time += PAUSE;
        self.hover_at(place);
        // It is beside the menu, if one is open.
        self.harness.shell.context_menus.close();
        // As in the shell, it gets the focus with the click.
        self.harness.focus = Some(self.id.clone());
        for _ in 0..times {
            self.button(place, button, true);
            self.button(place, button, false);
        }
        self.harness.settle();
    }

    fn button(&mut self, place: Pos2, button: u8, pressed: bool) {
        self.step(vec![UiEvent::PointerButton {
            pos: place.into(),
            button,
            pressed,
            modifiers: self.harness.modifiers,
        }]);
    }

    /// Where the panel is, from its own corner.
    #[must_use]
    pub fn rect(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.harness.view(&self.id).size)
    }

    fn check_place(&self, place: Pos2) {
        assert!(
            self.rect().contains(place),
            "{place:?} is outside of the panel {}, which has the size {:?}",
            self.id,
            self.rect().size()
        );
    }

    /// Moves the pointer to a place in the panel, in points from its corner.
    ///
    /// # Panics
    ///
    /// Panics if the place is outside of the panel.
    pub fn hover_at(&mut self, place: Pos2) {
        self.check_place(place);
        self.step(vec![UiEvent::PointerMoved(place.into())]);
        self.harness.settle();
    }

    /// Moves the pointer out of the panel.
    pub fn leave(&mut self) {
        self.step(vec![UiEvent::PointerGone]);
        self.harness.settle();
    }

    /// Turns the wheel at a place in the panel, by this many points. Up is positive.
    ///
    /// # Panics
    ///
    /// Panics if the place is outside of the panel.
    pub fn scroll_at(&mut self, place: Pos2, delta: Vec2) {
        self.hover_at(place);
        self.step(vec![UiEvent::Scroll {
            delta: delta.into(),
            unit: scroll_unit::POINT,
            modifiers: self.harness.modifiers,
            phase: touch_phase::MOVE,
            source: scroll_source::UNKNOWN,
        }]);
        self.harness.settle();
    }

    /// Puts a finger on the widget with this name, and lifts it after a second. egui takes that for a click with the other
    /// button of the mouse. See [`TestPanel::widget`].
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    pub fn long_touch(&mut self, name: &str) {
        let place = self.widget(name).rect.center();
        self.long_touch_at(place);
    }

    /// Puts a finger on a place in the panel, in points from its corner, and lifts it after a second. See
    /// [`TestPanel::long_touch`].
    ///
    /// # Panics
    ///
    /// Panics if the place is outside of the panel.
    pub fn long_touch_at(&mut self, place: Pos2) {
        self.check_place(place);
        self.harness.time += PAUSE;
        self.harness.shell.context_menus.close();
        self.harness.focus = Some(self.id.clone());
        self.touch(touch_phase::START, [place]);
        self.harness.pass(LONG_TOUCH);
        self.touch(touch_phase::END, [place]);
        self.harness.settle();
    }

    /// Puts two fingers on the panel, to the left and right of a place, and moves them until they are `factor` times as
    /// far apart. Above 1, that usually enlarges something.
    ///
    /// They are 200 points apart at most. As in the shell, the first finger also moves the pointer and presses its
    /// button.
    ///
    /// # Panics
    ///
    /// Panics if the fingers would be outside of the panel, or if `factor` is not above 0.
    pub fn pinch_at(&mut self, place: Pos2, factor: f32) {
        assert!(
            factor > 0.0,
            "the fingers can't be {factor} times as far apart"
        );
        let fingers = |distance: f32| [-0.5, 0.5].map(|side| place + vec2(side * distance, 0.0));
        for finger in fingers(PINCH) {
            self.check_place(finger);
        }
        let from = PINCH / factor.max(1.0);
        let to = from * factor;
        self.harness.time += PAUSE;
        self.harness.shell.context_menus.close();
        self.harness.focus = Some(self.id.clone());
        self.touch(touch_phase::START, fingers(from));
        for frame in 1..=DRAG_FRAMES {
            let part = f32::from(frame) / f32::from(DRAG_FRAMES);
            self.touch(touch_phase::MOVE, fingers(from + (to - from) * part));
        }
        self.touch(touch_phase::END, fingers(to));
        self.harness.settle();
    }

    /// The same for some fingers, in one frame. The first one is also the pointer, as in the shell.
    fn touch<const N: usize>(&mut self, phase: u8, fingers: [Pos2; N]) {
        let view = self.harness.views.get_mut(&self.id);
        view.expect("the panel is not open").is_touched = phase != touch_phase::END;
        let mut events = Vec::new();
        for (id, finger) in (0..).zip(fingers) {
            let pos = finger.into();
            events.push(UiEvent::Touch {
                device: 0,
                id,
                phase,
                pos,
                force: None,
            });
            if id > 0 {
                continue;
            }
            events.push(UiEvent::PointerMoved(pos));
            if phase != touch_phase::MOVE {
                events.push(UiEvent::PointerButton {
                    pos,
                    button: button::PRIMARY,
                    pressed: phase == touch_phase::START,
                    modifiers: self.harness.modifiers,
                });
            }
            if phase == touch_phase::END {
                events.push(UiEvent::PointerGone);
            }
        }
        self.step(events);
    }

    /// Drags from one place in the panel to another one, in points from its corner.
    ///
    /// If the module starts a drag with [`Host::start_drag`](crate::Host::start_drag), this returns what is dragged.
    /// The panel can accept that itself. See [`TestPanel::drop_at`] for a drag from elsewhere.
    ///
    /// # Panics
    ///
    /// Panics if one of the places is outside of the panel.
    pub fn drag_at(&mut self, from: Pos2, to: Pos2) -> Option<Dragged> {
        self.check_place(to);
        self.harness.time += PAUSE;
        self.hover_at(from);
        self.harness.focus = Some(self.id.clone());
        self.button(from, button::PRIMARY, true);
        for frame in 1..=DRAG_FRAMES {
            let place = from.lerp(to, f32::from(frame) / f32::from(DRAG_FRAMES));
            self.step_over(vec![UiEvent::PointerMoved(place.into())], place);
        }
        let release = UiEvent::PointerButton {
            pos: to.into(),
            button: button::PRIMARY,
            pressed: false,
            modifiers: self.harness.modifiers,
        };
        let accepts = self.step_over(vec![release], to);
        let dragged = self.harness.shell.drag.take();
        let dragged = dragged.map(|drag| {
            let accepted = accepts && self.drop_items(to, &drag.items);
            // Files and items of other modules are taken without a word to them.
            self.harness.module.drag_ended(accepted, &self.harness.host);
            self.harness.after_call();
            Dragged {
                label: drag.label,
                items: drag.items,
                accepted,
            }
        });
        self.harness.settle();
        dragged
    }

    /// Drags the widget with this name to a place in the panel. See [`TestPanel::drag_at`].
    ///
    /// # Panics
    ///
    /// Panics if there is none that can be seen, or more than one.
    pub fn drag(&mut self, name: &str, to: Pos2) -> Option<Dragged> {
        let from = self.widget(name).rect.center();
        self.drag_at(from, to)
    }

    /// Drags something from another panel, or files from the desktop, to a place in this panel and drops it. Returns
    /// whether the module has accepted it.
    ///
    /// # Panics
    ///
    /// Panics if the place is outside of the panel.
    pub fn drop_at(&mut self, place: Pos2, items: &[SelectionItem]) -> bool {
        self.check_place(place);
        let accepts = self
            .harness
            .drag_over(&self.id, Vec::new(), place, items, None);
        let accepted = accepts && self.drop_items(place, items);
        self.harness.settle();
        accepted
    }

    /// The button is up. The module gets the items now.
    fn drop_items(&mut self, place: Pos2, items: &[SelectionItem]) -> bool {
        let dropped = Some(items.to_vec());
        self.harness
            .drag_over(&self.id, Vec::new(), place, items, dropped)
    }

    /// What the module calls the panel. Without that, it is the title in the manifest.
    #[must_use]
    pub fn title(&self) -> String {
        let shell = self.harness.shell;
        let manifest = shell.panel(&self.id).map(|panel| panel.title.clone());
        let title = shell.panel_states.title(&self.id).or(manifest);
        title.unwrap_or_default()
    }

    /// Whether the module says that the panel has changes that are not saved.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.harness.shell.panel_states.is_modified(&self.id)
    }

    /// Has the module save the changes in the panel, as the shell's menu does.
    ///
    /// # Errors
    ///
    /// Returns the reason of the module.
    pub fn save(&mut self) -> Result<(), SaveError> {
        let Harness { module, host, .. } = &mut *self.harness;
        let saved = module.save_panel(&self.id, host);
        self.harness.after_call();
        saved
    }

    /// Whether the panel can do this at the moment. The shell enables its menu item then.
    #[must_use]
    pub fn can(&self, command: StandardCommand) -> bool {
        self.harness.shell.panel_states.can_run(&self.id, command)
    }

    /// Whether the panel gets these keys although they can be a shortcut, such as `Mod+F`. See
    /// [`Host::take_keys`](crate::Host::take_keys).
    #[must_use]
    pub fn takes(&self, shortcut: &str) -> bool {
        let drawn = self.harness.views.get(&self.id);
        let drawn = drawn.and_then(|view| view.drawn.as_ref());
        drawn.is_some_and(|drawn| drawn.taken.iter().any(|one| one == shortcut))
    }

    /// Has the panel do a standard command, as the shell's menu does.
    ///
    /// # Panics
    ///
    /// Panics if the panel can't do that at the moment.
    pub fn standard_command(&mut self, command: StandardCommand) {
        assert!(
            self.can(command),
            "the panel {} does not offer {command:?}",
            self.id
        );
        self.harness.focus = Some(self.id.clone());
        let Harness { module, host, .. } = &mut *self.harness;
        module.standard_command(&self.id, command, host);
        self.harness.after_call();
    }

    /// Closes the panel. The shell would first ask whether to save changes.
    pub fn close(self) {
        self.harness.close(&self.id);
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
                physical: None,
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
        let menu = self.harness.menu();
        assert!(menu.is_none(), "the menu has the keyboard focus");
    }

    /// Goes on by one frame with this input.
    fn step(&mut self, events: Vec<UiEvent>) {
        if !self.harness.is_open(&self.id) {
            // The module has closed it after what came before, such as the key that is still held down.
            return;
        }
        self.harness.time += FRAME;
        self.harness.draw(&self.id, events);
        self.harness.deliver();
    }

    /// Like [`TestPanel::step`]. If the module drags something, that is over the panel. Returns whether the module
    /// accepts it.
    fn step_over(&mut self, events: Vec<UiEvent>, place: Pos2) -> bool {
        let drag = self.harness.shell.drag.borrow().clone();
        match drag {
            Some(drag) => self
                .harness
                .drag_over(&self.id, events, place, &drag.items, None),
            None => {
                self.step(events);
                false
            }
        }
    }
}

/// What a module has dragged out of a panel.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Dragged {
    /// What the shell shows at the pointer.
    pub label: String,
    /// What others can take.
    pub items: Vec<SelectionItem>,
    /// Whether the panel has taken it itself.
    pub accepted: bool,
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
