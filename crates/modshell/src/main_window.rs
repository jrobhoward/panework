//! The size of the shell's window. It is saved with the layout, since floating panels have their places in it.
//!
//! Where the window is stays up to the system. On Wayland, a program can't know that.

use eframe::Frame;
use egui::{Context, Event, Rect, TouchPhase, Vec2, ViewportBuilder, ViewportCommand, pos2, vec2};
use serde::{Deserialize, Serialize};

/// The size at the first start.
const FIRST: Vec2 = vec2(1024.0, 700.0);
/// The smallest and largest width or height that is used again.
const LIMITS: (f32, f32) = (200.0, 16_384.0);
/// How much of the monitors a window may take that was made for others. The rest is for its title bar and the desktop's
/// own bars.
const SHARE: f32 = 0.9;
/// Seconds after the start in which the system may still change the size of the window.
const SETTLING: f64 = 1.0;

/// What is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowSize {
    /// Width and height while the window is not maximized. In the system's points, which don't depend on the size of the
    /// interface.
    size: [f32; 2],
    maximized: bool,
    /// The monitors that there were, see [`Monitors`].
    monitors: Vec<[i32; 4]>,
}

/// The shell's window while the shell runs.
#[derive(Debug, Default)]
pub(crate) struct MainWindow {
    now: WindowSize,
    /// Whether the window should be maximized, but is not yet.
    maximize: bool,
    /// The monitors that the size was made for, until it is clear whether it fits on those that there are.
    made_for: Option<Vec<[i32; 4]>>,
    monitors: Monitors,
    /// The size that a layout wants, until the window has it.
    wanted: Option<WindowSize>,
    /// From when on the system has had enough time for the size, in egui's time. `None` before the next frame.
    settled_at: Option<f64>,
    /// See [`Self::is_settled`].
    is_settled: bool,
}

/// The monitors that there are now.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Monitors {
    /// Left, top, width and height of each, in the system's own units. Only for finding out whether they are the same.
    all: Vec<[i32; 4]>,
    /// The space that they have together, in the system's points. It can be wrong for monitors with a scale such as 150 %,
    /// and for rotated ones, because winit knows too little of them on Wayland.
    space: Vec2,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self {
            size: FIRST.into(),
            maximized: false,
            monitors: Vec::new(),
        }
    }
}

impl WindowSize {
    /// Gives a new window this size.
    pub(crate) fn apply(&self, viewport: ViewportBuilder) -> ViewportBuilder {
        let viewport = viewport
            .with_inner_size(self.usable())
            .with_maximized(self.maximized);
        // eframe would make the window fit on one monitor, also if it was stretched across two. Its code says that Windows
        // does not show a larger one at all.
        viewport.with_clamp_size_to_monitor_size(!cfg!(target_os = "linux"))
    }

    /// The size, without what a damaged file can say.
    fn usable(&self) -> Vec2 {
        let (min, max) = LIMITS;
        let size = Vec2::from(self.size);
        if size.is_finite() {
            size.clamp(Vec2::splat(min), Vec2::splat(max))
        } else {
            FIRST
        }
    }
}

impl MainWindow {
    /// For a window that was created with `size`.
    pub(crate) fn new(size: WindowSize) -> Self {
        Self {
            maximize: size.maximized,
            made_for: Some(size.monitors.clone()),
            now: size,
            ..Self::default()
        }
    }

    /// What to save.
    pub(crate) fn size(&self) -> &WindowSize {
        &self.now
    }

    /// Gives the window another size. That can take some frames.
    pub(crate) fn change(&mut self, wanted: WindowSize) {
        let size = self.fitting(wanted.usable(), &wanted.monitors).into();
        self.wanted = Some(WindowSize { size, ..wanted });
        self.maximize = false;
        self.made_for = None;
        self.settled_at = None;
        self.is_settled = false;
    }

    pub(crate) fn set_monitors(&mut self, monitors: Monitors) {
        self.monitors = monitors;
    }

    /// Whether the window has had the size from the start, or from a layout, for a while, or the user does something
    /// already. What is in it may be moved around until then.
    pub(crate) fn is_settled(&self) -> bool {
        self.is_settled
    }

    /// Notes the size that the window has in this frame, and asks the system for what is missing after the start. Returns
    /// whether the size has changed.
    pub(crate) fn follow(&mut self, ctx: &Context) -> bool {
        let (time, acts, has_size, maximized, fullscreen) = ctx.input(|input| {
            let acts = input.events.iter().any(|event| {
                // Not when something is released: that can belong to the click that has chosen a layout.
                matches!(
                    event,
                    Event::PointerButton { pressed: true, .. }
                        | Event::Key { pressed: true, .. }
                        | Event::Touch {
                            phase: TouchPhase::Start,
                            ..
                        }
                )
            });
            let window = input.viewport();
            let has_size = input.raw.screen_rect.is_some();
            // On macOS, egui only learns it at the start. A maximized window counts as a large one there.
            let maximized = window.maximized == Some(true) && !cfg!(target_os = "macos");
            let fullscreen = window.fullscreen == Some(true);
            (input.time, acts, has_size, maximized, fullscreen)
        });
        let settled_at = *self.settled_at.get_or_insert(time + SETTLING);
        self.is_settled |= acts || time > settled_at;
        if self.maximize {
            self.maximize = false;
            if !maximized {
                // On X11, a window can't be maximized before it is shown.
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                return false;
            }
        }
        if !has_size || fullscreen {
            return false;
        }
        let mut now = WindowSize {
            size: self.now.size,
            maximized,
            monitors: self.monitors.all.clone(),
        };
        if !maximized {
            let size = ctx.viewport_rect().size() * ctx.zoom_factor();
            now.size = size.into();
            self.fit(ctx, size);
        }
        let changed = now != self.now;
        self.now = now;
        self.ask_for_wanted(ctx);
        changed
    }

    /// Asks the system for the size that a layout wants, until the window has it or is settled.
    fn ask_for_wanted(&mut self, ctx: &Context) {
        let Some(wanted) = self.wanted.take().filter(|_| !self.is_settled) else {
            return;
        };
        let difference = Vec2::from(wanted.size) - Vec2::from(self.now.size);
        let has_size = difference.abs().max_elem() < 1.0;
        match (self.now.maximized, wanted.maximized) {
            (true, true) => return,
            // It gets its size when it is not maximized any more.
            (true, false) => ctx.send_viewport_cmd(ViewportCommand::Maximized(false)),
            (false, false) if has_size => return,
            (false, is_maximized) => {
                let size = Vec2::from(wanted.size) / ctx.zoom_factor();
                if !has_size {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                }
                if is_maximized {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                }
            }
        }
        // The system may not do it at once, or not at all.
        self.wanted = Some(wanted);
        ctx.request_repaint();
    }

    /// The size that a window of this size should have that was made for these monitors. It is smaller if there are others
    /// now, and the window is too large for them.
    fn fitting(&self, size: Vec2, made_for: &[[i32; 4]]) -> Vec2 {
        if self.monitors.all.is_empty() || made_for == self.monitors.all {
            size
        } else {
            size.min(self.monitors.space * SHARE)
        }
    }

    /// Makes the window smaller if it was made for other monitors and is too large for these.
    fn fit(&mut self, ctx: &Context, size: Vec2) {
        if self.monitors.all.is_empty() {
            return;
        }
        let Some(made_for) = self.made_for.take() else {
            return;
        };
        let fitting = self.fitting(size, &made_for);
        if fitting == size {
            return;
        }
        let fitting = fitting / ctx.zoom_factor();
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(fitting));
        if !self.is_settled {
            // On Wayland, the system's answer to the first frame can bring the old size back. So look again.
            self.made_for = Some(made_for);
            ctx.request_repaint();
        }
    }
}

impl Monitors {
    /// Empty if there is no window.
    pub(crate) fn of(frame: &Frame) -> Self {
        let Some(window) = frame.winit_window() else {
            return Self::default();
        };
        let mut all = Vec::new();
        let mut space = Rect::NOTHING;
        for monitor in window.available_monitors() {
            let (place, size) = (monitor.position(), monitor.size());
            let size_of = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
            all.push([place.x, place.y, size_of(size.width), size_of(size.height)]);
            let scale = monitor.scale_factor();
            let place = place.to_logical::<f32>(scale);
            // On Wayland, winit rounds the scale of a monitor up, but not that of a window.
            let same = scale.ceil() == window.scale_factor().ceil();
            let size = size.to_logical::<f32>(if same { window.scale_factor() } else { scale });
            let size = vec2(size.width, size.height);
            space |= Rect::from_min_size(pos2(place.x, place.y), size);
        }
        all.sort_unstable();
        // On Wayland, winit has each of them twice.
        all.dedup();
        Self {
            all,
            space: if space.is_positive() {
                space.size()
            } else {
                Vec2::INFINITY
            },
        }
    }
}

#[cfg(test)]
#[path = "main_window_tests.rs"]
mod main_window_tests;
