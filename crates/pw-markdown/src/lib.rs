//! Draws texts in Markdown, for the shell and for modules, which use it through the SDK.
//!
//! It supports two egui versions, each with a feature. Exactly one of them has to be on.
#![forbid(unsafe_code)]

use std::cell::RefCell;

#[cfg(feature = "egui-035")]
use egui_035 as egui;
#[cfg(all(feature = "egui-038", not(feature = "egui-035")))]
use egui_038 as egui;
#[cfg(feature = "egui-035")]
use egui_commonmark_035 as egui_commonmark;
#[cfg(all(feature = "egui-038", not(feature = "egui-035")))]
use egui_commonmark_038 as egui_commonmark;

use egui::epaint::TextShape;
use egui::layers::ShapeIdx;
use egui::{Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use egui_commonmark::{AlertBundle, CommonMarkCache, CommonMarkViewer};
use pulldown_cmark::{Event, Options, Parser};

#[cfg(all(feature = "egui-035", feature = "egui-038"))]
compile_error!("turn on only one egui version; `egui-038` is a default feature");
#[cfg(not(any(feature = "egui-035", feature = "egui-038")))]
compile_error!("turn on the feature of one egui version");

/// What the button to copy code shows, before and after a click. The fonts of the SDK have neither.
const COPY: &str = "🗐";
const COPIED: &str = "✔";
/// What notes and warnings begin with, instead of an emoji for each kind. They have different colours and titles.
const NOTE: char = '•';
/// How deep lists, quotes and everything else can be nested. Each level takes more time and memory than the one before:
/// with some thousands, the program would run out of memory.
const MAX_DEPTH: usize = 32;

thread_local! {
    /// Keeps nothing of a text. But a new one would look for loaders of images each time, and warn that there are none.
    static CACHE: RefCell<CommonMarkCache> = RefCell::default();
}

/// Draws a text in Markdown, in the width that `ui` has.
///
/// It can have headings, lists, check boxes, tables, quotes, code and links. The text can be a part of the module, or
/// made while it runs: it is read again in each frame, so a change shows at once. It does not scroll by itself: wrap it
/// in an `egui::ScrollArea` if it can be long.
///
/// A click on a link opens it in the browser of the system, if it starts with `http://`, `https://` or `mailto:`. The
/// shell refuses all others, so links to files and to other parts of the text do nothing. Code is monospaced, and can
/// have lines and corners of boxes. Images are not shown, and HTML appears as it was written. So does the whole text if
/// lists or quotes in it are nested more than 32 times.
pub fn show(ui: &mut Ui, text: &str) {
    if is_too_deep(text) {
        ui.label(text);
        return;
    }
    let (ctx, layer) = (ui.ctx().clone(), ui.layer_id());
    let first = ctx.graphics_mut(|graphics| graphics.entry(layer).next_idx());
    // Nothing is borrowed while the text is drawn.
    let mut cache = CACHE.take();
    // Two texts in one place would otherwise give their tables the same ID.
    ui.push_id(ui.next_auto_id(), |ui| {
        CommonMarkViewer::new()
            .alerts(notes())
            .show(ui, &mut cache, text);
    });
    CACHE.set(cache);
    ctx.graphics_mut(|graphics| {
        let list = graphics.entry(layer);
        for index in first.0..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(index), |clipped| replace_icon(&mut clipped.shape));
        }
    });
}

fn is_too_deep(text: &str) -> bool {
    let mut depth = 0_usize;
    // Exactly as `egui_commonmark` does it. With more options, such as the one for metadata, parts could be missed.
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_DEFINITION_LIST;
    Parser::new_ext(text, options).any(|event| {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > MAX_DEPTH
    })
}

fn notes() -> AlertBundle {
    let mut alerts = AlertBundle::gfm().into_alerts();
    for alert in &mut alerts {
        alert.icon = NOTE;
    }
    AlertBundle::from_alerts(alerts)
}

/// Draws what the button to copy code shows, if this is its text.
fn replace_icon(shape: &mut Shape) {
    let Shape::Text(text) = shape else {
        return;
    };
    let icon = match text.galley.text() {
        COPY => copy_icon(text),
        COPIED => copied_icon(text),
        _ => return,
    };
    *shape = icon;
}

/// Two sheets, one in front of the other.
fn copy_icon(text: &TextShape) -> Shape {
    let (area, stroke) = icon(text);
    let sheet = area.size() * 0.7;
    let front = Rect::from_min_size(area.max - sheet, sheet);
    let behind = Rect::from_min_size(area.min, sheet);
    // Of the one behind, only the part that the other one doesn't cover.
    let points = vec![
        pos2(front.left(), behind.bottom()),
        behind.left_bottom(),
        behind.left_top(),
        behind.right_top(),
        pos2(behind.right(), front.top()),
    ];
    Shape::Vec(vec![
        Shape::line(points, stroke),
        Shape::rect_stroke(front, 1.0, stroke, StrokeKind::Middle),
    ])
}

/// A check mark.
fn copied_icon(text: &TextShape) -> Shape {
    let (area, stroke) = icon(text);
    let place = |x: f32, y: f32| area.min + vec2(x, y) * area.size();
    Shape::line(
        vec![place(0.0, 0.55), place(0.35, 0.9), place(1.0, 0.1)],
        stroke,
    )
}

/// Where an icon goes, and how its lines look.
fn icon(text: &TextShape) -> (Rect, Stroke) {
    let place = Rect::from_min_size(text.pos, text.galley.size());
    let size = vec2(0.5, 0.6) * place.height();
    let color = text.override_text_color.unwrap_or(text.fallback_color);
    (
        Rect::from_center_size(place.center(), size),
        Stroke::new(1.0, color),
    )
}
