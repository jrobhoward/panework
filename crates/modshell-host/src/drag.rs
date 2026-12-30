use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use egui::{Context, CursorIcon, Id, Key, LayerId, Order, TextStyle, vec2};
use modshell_abi::message::{Drag, DragStart, SelectionItem, kind};
use modshell_abi::status;
use tracing::warn;

/// Longest label or title that is shown, in characters.
const MAX_LABEL: usize = 60;

/// What is being dragged to a panel, if anything. It comes from another panel, or from the desktop.
///
/// Panels ask what is over them when they are shown, and report whether their module accepts it. After all
/// panels, [`Drags::advance`] decides how it goes on.
#[derive(Debug, Default)]
pub(crate) struct Drags {
    current: RefCell<Option<Current>>,
    /// The module and panel that is being drawn.
    drawing: RefCell<Option<(usize, String)>>,
    /// Whether the module that is being drawn accepts what is over its panel.
    accepts: Cell<bool>,
}

#[derive(Debug)]
struct Current {
    /// `None` for files, for which the system shows something.
    label: Option<String>,
    items: Vec<SelectionItem>,
    /// The kinds of the items, each one once.
    kinds: Vec<String>,
    /// The module and panel that it comes from. `None` for files from the desktop.
    from: Option<(usize, String)>,
    /// Whether that panel was shown in this frame.
    from_shown: bool,
    /// Whether files are still held over the window.
    files_held: bool,
    /// The panel under the pointer in this frame.
    over: Option<Over>,
    /// Whether the panel under the pointer accepted in the last frame.
    accepts: bool,
    /// The panel that gets the items in the next frame. The button is up by then.
    dropping: Option<Over>,
    /// The frame that [`Drags::advance`] was called in last. egui can run a frame in several passes.
    advanced_in: Option<u64>,
}

#[derive(Debug, Clone)]
struct Over {
    panel_id: String,
    /// In the panel.
    pos: [f32; 2],
    accepts: bool,
}

/// How a drag ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ended {
    /// The module that started it, if one did.
    pub(crate) module: Option<usize>,
    pub(crate) accepted: bool,
}

impl Drags {
    /// Call it right before and after a module draws a panel.
    pub(crate) fn set_drawing(&self, panel: Option<(usize, &str)>) {
        let panel = panel.map(|(module, panel_id)| (module, panel_id.to_owned()));
        self.drawing.replace(panel);
        self.accepts.set(false);
    }

    /// The panel that this module is drawing.
    pub(crate) fn drawing(&self, module: usize) -> Option<String> {
        let drawing = self.drawing.borrow();
        let drawing = drawing.as_ref().filter(|(index, _)| *index == module);
        drawing.map(|(_, panel_id)| panel_id.clone())
    }

    /// Starts a drag from the panel that is being drawn. Returns a code from [`status`].
    pub(crate) fn start(&self, module: usize, start: DragStart) -> i32 {
        let drawing = self.drawing.borrow();
        let Some(from) = drawing.as_ref().filter(|(index, _)| *index == module) else {
            return status::NOT_FOUND;
        };
        let mut current = self.current.borrow_mut();
        if current.is_some() {
            return status::BUSY;
        }
        let mut kinds: Vec<String> = start.items.iter().map(|item| item.kind.clone()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        *current = Some(Current {
            label: Some(shorten(&start.label)),
            items: start.items,
            kinds,
            from: Some(from.clone()),
            from_shown: true,
            files_held: false,
            over: None,
            accepts: false,
            dropping: None,
            advanced_in: None,
        });
        status::OK
    }

    /// Looks for files that the user drags to the window from outside. Call it before all panels.
    pub(crate) fn find_files(&self, ctx: &Context) {
        // In a second pass of a frame, egui has no dropped files any more. They are in `dropping` by then.
        let (hovering, dropped) = ctx.input(|input| {
            let dropped = input.raw.dropped_files.iter();
            let dropped: Vec<PathBuf> = dropped.map(|file| file.path().to_owned()).collect();
            (!input.raw.hovered_files.is_empty(), dropped)
        });
        let is_new = hovering || !dropped.is_empty();
        let files_held = hovering && dropped.is_empty();
        let items = file_items(dropped);
        let mut current = self.current.borrow_mut();
        match &mut *current {
            Some(current) if current.from.is_none() && current.dropping.is_none() => {
                current.files_held = files_held;
                current.items = items;
            }
            None if is_new => {
                *current = Some(Current {
                    label: None,
                    items,
                    kinds: vec![kind::FILE.to_owned()],
                    from: None,
                    from_shown: false,
                    files_held,
                    over: None,
                    accepts: false,
                    dropping: None,
                    advanced_in: None,
                });
            }
            _ => {}
        }
    }

    /// The module that is being drawn accepts what is over its panel. Returns a code from [`status`].
    pub(crate) fn accept(&self, module: usize) -> i32 {
        let drawing = self.drawing.borrow();
        if !drawing.as_ref().is_some_and(|(index, _)| *index == module) {
            return status::NOT_FOUND;
        }
        self.accepts.set(true);
        status::OK
    }

    /// Whether the module accepted, since it began to draw.
    pub(crate) fn accepts(&self) -> bool {
        self.accepts.get()
    }

    /// What a panel has to be told in this frame. `pos` is the pointer in the panel, if it is there. Call it
    /// for each panel that is shown.
    pub(crate) fn at(&self, panel_id: &str, pos: Option<[f32; 2]>) -> Option<Drag> {
        let mut current = self.current.borrow_mut();
        let current = current.as_mut()?;
        let from = current.from.as_ref();
        current.from_shown |= from.is_some_and(|(_, from)| from == panel_id);
        let (pos, dropped) = match &current.dropping {
            Some(target) if target.panel_id == panel_id => {
                (target.pos, Some(current.items.clone()))
            }
            Some(_) => return None,
            None => (pos?, None),
        };
        Some(Drag {
            pos,
            kinds: current.kinds.clone(),
            dropped,
        })
    }

    /// Notes what the module answered, now or when it drew last.
    pub(crate) fn report(&self, panel_id: &str, pos: [f32; 2], accepts: bool) {
        if let Some(current) = &mut *self.current.borrow_mut() {
            current.over = Some(Over {
                panel_id: panel_id.to_owned(),
                pos,
                accepts,
            });
        }
    }

    /// Moves on to the next frame, and shows the label at the pointer. Call it after all panels.
    pub(crate) fn advance(&self, ctx: &Context) -> Option<Ended> {
        let frame = ctx.cumulative_frame_nr();
        let (pointer, down, escape) = ctx.input(|input| {
            (
                input.pointer.latest_pos(),
                input.pointer.any_down(),
                input.key_pressed(Key::Escape),
            )
        });
        let mut slot = self.current.borrow_mut();
        let current = slot.as_mut()?;
        if current.advanced_in != Some(frame) {
            current.advanced_in = Some(frame);
            let over = current.over.take();
            let from_shown = std::mem::take(&mut current.from_shown);
            let accepts = over.as_ref().is_some_and(|over| over.accepts);
            let is_file = current.from.is_none();
            let held = if is_file { current.files_held } else { down };
            let goes_on = if current.dropping.is_some() {
                // Whether it was dropped is known now.
                false
            } else if is_file {
                // The system decides when it is cancelled. There are no paths then.
                held || (accepts && !current.items.is_empty())
            } else {
                from_shown && pointer.is_some() && !escape && (held || accepts)
            };
            if !goes_on {
                let ended = Ended {
                    module: current.from.as_ref().map(|(module, _)| *module),
                    accepted: current.dropping.is_some() && accepts,
                };
                *slot = None;
                drop(slot);
                // The panel under the pointer may show that it accepts.
                ctx.request_repaint();
                return Some(ended);
            }
            if !held {
                // The module has not seen the items yet, only their kinds.
                current.dropping = over;
                ctx.request_repaint();
            }
            current.accepts = accepts;
        }
        let label = current.label.clone();
        let accepts = current.accepts;
        drop(slot);
        if let Some(label) = label {
            show_label(ctx, label, accepts);
        }
        None
    }
}

fn show_label(ctx: &Context, label: String, accepts: bool) {
    let Some(pointer) = ctx.input(|input| input.pointer.latest_pos()) else {
        return;
    };
    ctx.set_cursor_icon(if accepts {
        CursorIcon::Copy
    } else {
        CursorIcon::NoDrop
    });
    let style = ctx.global_style();
    let visuals = &style.visuals;
    let layer = LayerId::new(Order::Tooltip, Id::unique("modshell drag"));
    let painter = ctx.layer_painter(layer);
    let font = TextStyle::Body.resolve(&style);
    let galley = painter.layout_no_wrap(label, font, visuals.text_color());
    let place = pointer + vec2(16.0, 12.0);
    let background = galley.rect.translate(place.to_vec2()).expand(4.0);
    painter.rect_filled(
        background,
        visuals.menu_corner_radius,
        visuals.window_fill(),
    );
    painter.galley(place, galley, visuals.text_color());
}

fn file_items(paths: Vec<PathBuf>) -> Vec<SelectionItem> {
    let items = paths.into_iter().filter_map(|path| {
        let Some(name) = path.to_str() else {
            warn!(path = %path.display(), "can't pass on a file whose name is not Unicode");
            return None;
        };
        Some(SelectionItem {
            kind: kind::FILE.to_owned(),
            data: name.as_bytes().to_vec(),
        })
    });
    items.collect()
}

/// Makes a label fit on one line. It comes from a module, so it can be anything.
pub(crate) fn shorten(label: &str) -> String {
    let mut chars = label.chars().filter(|c| !c.is_control());
    let mut short: String = chars.by_ref().take(MAX_LABEL).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod drag_tests;
