use std::time::Duration;

use pw_abi::{
    CANVAS_BIT, FrameOut, ImeArea, Primitive, TextureFilter, TextureOptions, TexturePatch,
    TextureWrap, UiOutput, VERTEX_SIZE, Vertex, cursor,
};

use crate::egui::epaint::{ImageDelta, Mesh, Primitive as EguiPrimitive, textures};
use crate::egui::{Context, CursorIcon, FullOutput, OutputCommand, Rect, TextureId, ViewportId};
use crate::version;

/// Turns what egui drew into the message for the shell.
pub(crate) fn convert(ctx: &Context, output: FullOutput) -> FrameOut {
    let FullOutput {
        platform_output,
        textures_delta,
        shapes,
        pixels_per_point,
        viewport_output,
        ..
    } = output;
    let mut frame = FrameOut {
        cursor: cursor_code(platform_output.cursor_icon),
        ime: platform_output.ime.map(|ime| ImeArea {
            rect: rect(ime.rect),
            cursor_rect: rect(ime.cursor_rect),
            purpose: version::ime_purpose(&ime),
            interrupt: ime.should_interrupt_composition,
        }),
        repaint_after_ms: viewport_output
            .get(&ViewportId::ROOT)
            .and_then(|viewport| repaint_after_ms(viewport.repaint_delay)),
        ..FrameOut::default()
    };
    for command in platform_output.commands {
        match command {
            OutputCommand::CopyText(text) => frame.outputs.push(UiOutput::CopyText(text)),
            OutputCommand::OpenUrl(open) => frame.outputs.push(UiOutput::OpenUrl(open.url)),
            // There is no message for the others. See docs/GAPS.md.
            _ => {}
        }
    }
    // The others are canvases, which belong to the shell.
    let (set, free) = version::take_textures(textures_delta);
    for (id, delta) in set {
        if let TextureId::Managed(id) = id {
            frame.textures_set.push(texture_patch(id, &delta));
        }
    }
    for id in free {
        if let TextureId::Managed(id) = id {
            frame.textures_free.push(id);
        }
    }
    for clipped in ctx.tessellate(shapes, pixels_per_point) {
        // Paint callbacks are for a renderer, which modules don't have. They can use a canvas.
        if let EguiPrimitive::Mesh(mesh) = clipped.primitive {
            frame.primitives.push(primitive(clipped.clip_rect, mesh));
        }
    }
    frame
}

fn primitive(clip_rect: Rect, mesh: Mesh) -> Primitive {
    let texture_id = match mesh.texture_id {
        TextureId::Managed(id) => id,
        TextureId::User(id) => id | CANVAS_BIT,
    };
    let mut vertices = Vec::with_capacity(mesh.vertices.len() * VERTEX_SIZE);
    for vertex in &mesh.vertices {
        let vertex = Vertex {
            pos: vertex.pos.into(),
            uv: vertex.uv.into(),
            rgba: vertex.color.to_array(),
        };
        vertices.extend_from_slice(&vertex.to_le_bytes());
    }
    Primitive {
        clip_rect: rect(clip_rect),
        texture_id,
        indices: mesh.indices,
        vertices,
    }
}

fn texture_patch(id: u64, delta: &ImageDelta) -> TexturePatch {
    let (size, rgba) = version::pixels(&delta.image);
    TexturePatch {
        id,
        pos: delta.pos.map(pixels),
        size: pixels(size),
        options: texture_options(delta.options),
        rgba,
    }
}

/// egui keeps textures within the host's `max_texture_side`, itself a `u32`. If that ever failed, the
/// host would refuse the patch.
fn pixels(xy: [usize; 2]) -> [u32; 2] {
    xy.map(|value| u32::try_from(value).unwrap_or(u32::MAX))
}

fn texture_options(options: textures::TextureOptions) -> TextureOptions {
    let filter = |filter| match filter {
        textures::TextureFilter::Nearest => TextureFilter::Nearest,
        textures::TextureFilter::Linear => TextureFilter::Linear,
    };
    TextureOptions {
        magnification: filter(options.magnification),
        minification: filter(options.minification),
        wrap: match options.wrap_mode {
            textures::TextureWrapMode::ClampToEdge => TextureWrap::ClampToEdge,
            textures::TextureWrapMode::Repeat => TextureWrap::Repeat,
            textures::TextureWrapMode::MirroredRepeat => TextureWrap::MirroredRepeat,
        },
        mipmap: options.mipmap_mode.map(filter),
    }
}

fn rect(rect: Rect) -> [f32; 4] {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
}

/// Rounds up, so that the shell doesn't wake up just before the time. egui uses `Duration::MAX` for
/// "no repaint needed".
fn repaint_after_ms(delay: Duration) -> Option<u64> {
    if delay == Duration::MAX {
        return None;
    }
    Some(u64::try_from(delay.as_micros().div_ceil(1000)).unwrap_or(u64::MAX))
}

fn cursor_code(icon: CursorIcon) -> u8 {
    CURSORS
        .iter()
        .find(|(_, known)| *known == icon)
        .map_or(cursor::DEFAULT, |(code, _)| *code)
}

const CURSORS: [(u8, CursorIcon); 35] = [
    (cursor::DEFAULT, CursorIcon::Default),
    (cursor::NONE, CursorIcon::None),
    (cursor::CONTEXT_MENU, CursorIcon::ContextMenu),
    (cursor::HELP, CursorIcon::Help),
    (cursor::POINTING_HAND, CursorIcon::PointingHand),
    (cursor::PROGRESS, CursorIcon::Progress),
    (cursor::WAIT, CursorIcon::Wait),
    (cursor::CELL, CursorIcon::Cell),
    (cursor::CROSSHAIR, CursorIcon::Crosshair),
    (cursor::TEXT, CursorIcon::Text),
    (cursor::VERTICAL_TEXT, CursorIcon::VerticalText),
    (cursor::ALIAS, CursorIcon::Alias),
    (cursor::COPY, CursorIcon::Copy),
    (cursor::MOVE, CursorIcon::Move),
    (cursor::NO_DROP, CursorIcon::NoDrop),
    (cursor::NOT_ALLOWED, CursorIcon::NotAllowed),
    (cursor::GRAB, CursorIcon::Grab),
    (cursor::GRABBING, CursorIcon::Grabbing),
    (cursor::ALL_SCROLL, CursorIcon::AllScroll),
    (cursor::RESIZE_HORIZONTAL, CursorIcon::ResizeHorizontal),
    (cursor::RESIZE_NE_SW, CursorIcon::ResizeNeSw),
    (cursor::RESIZE_NW_SE, CursorIcon::ResizeNwSe),
    (cursor::RESIZE_VERTICAL, CursorIcon::ResizeVertical),
    (cursor::RESIZE_EAST, CursorIcon::ResizeEast),
    (cursor::RESIZE_SOUTH_EAST, CursorIcon::ResizeSouthEast),
    (cursor::RESIZE_SOUTH, CursorIcon::ResizeSouth),
    (cursor::RESIZE_SOUTH_WEST, CursorIcon::ResizeSouthWest),
    (cursor::RESIZE_WEST, CursorIcon::ResizeWest),
    (cursor::RESIZE_NORTH_WEST, CursorIcon::ResizeNorthWest),
    (cursor::RESIZE_NORTH, CursorIcon::ResizeNorth),
    (cursor::RESIZE_NORTH_EAST, CursorIcon::ResizeNorthEast),
    (cursor::RESIZE_COLUMN, CursorIcon::ResizeColumn),
    (cursor::RESIZE_ROW, CursorIcon::ResizeRow),
    (cursor::ZOOM_IN, CursorIcon::ZoomIn),
    (cursor::ZOOM_OUT, CursorIcon::ZoomOut),
];
