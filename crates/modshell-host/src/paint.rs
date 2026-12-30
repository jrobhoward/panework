use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::{Vertex as EguiVertex, textures};
use egui::{
    Color32, ColorImage, Context, CursorIcon, Mesh, Rect, TextureHandle, TextureId, Vec2, pos2,
};
use modshell_abi::{
    CANVAS_BIT, Primitive, TextureFilter, TextureOptions, TexturePatch, TextureWrap, VERTEX_SIZE,
    Vertex, cursor,
};
use thiserror::Error;

/// What was wrong with a module's output.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum PaintError {
    #[error("texture {id} has the size {size:?}, but the limit is {max}")]
    TextureSize { id: u64, size: [u32; 2], max: usize },
    #[error("texture {id} has {actual} bytes instead of {expected}")]
    TextureBytes {
        id: u64,
        expected: usize,
        actual: usize,
    },
    #[error("texture {id} was changed outside its bounds")]
    PatchBounds { id: u64 },
    #[error("texture {id} does not exist")]
    UnknownTexture { id: u64 },
    #[error("a mesh has {bytes} bytes of vertices, not a multiple of the vertex size")]
    VertexBytes { bytes: usize },
    #[error("a mesh has {count} indices, not a multiple of three")]
    IndexCount { count: usize },
    #[error("a mesh refers to vertex {index}, but has only {vertices}")]
    IndexRange { index: u32, vertices: usize },
}

/// The textures of one panel, by the module's IDs.
#[derive(Default)]
pub(crate) struct Textures {
    images: HashMap<u64, TextureHandle>,
    /// The canvases of the last frame.
    canvases: HashMap<u64, TextureId>,
}

impl Textures {
    pub(crate) fn set_canvases(&mut self, canvases: HashMap<u64, TextureId>) {
        self.canvases = canvases;
    }

    pub(crate) fn apply(&mut self, ctx: &Context, patch: &TexturePatch) -> Result<(), PaintError> {
        let id = patch.id;
        let max = ctx.input(|input| input.max_texture_side);
        let size_error = || PaintError::TextureSize {
            id,
            size: patch.size,
            max,
        };
        let size = to_usize(patch.size).ok_or_else(size_error)?;
        if size.iter().any(|side| *side == 0 || *side > max) {
            return Err(size_error());
        }
        let expected = size[0]
            .checked_mul(size[1])
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(size_error)?;
        if patch.rgba.len() != expected {
            return Err(PaintError::TextureBytes {
                id,
                expected,
                actual: patch.rgba.len(),
            });
        }
        let image = || ColorImage::from_rgba_premultiplied(size, &patch.rgba);
        let options = texture_options(patch.options);
        match (patch.pos, self.images.get_mut(&id)) {
            (None, Some(texture)) => texture.set(image(), options),
            (None, None) => {
                let texture = ctx.load_texture("module texture", image(), options);
                self.images.insert(id, texture);
            }
            (Some(_), None) => return Err(PaintError::UnknownTexture { id }),
            (Some(pos), Some(texture)) => {
                let error = PaintError::PatchBounds { id };
                let pos = to_usize(pos).ok_or(error.clone())?;
                let bounds = texture.resolution();
                let fits = |axis: usize| {
                    pos[axis]
                        .checked_add(size[axis])
                        .is_some_and(|end| end <= bounds[axis])
                };
                if !fits(0) || !fits(1) {
                    return Err(error);
                }
                texture.set_partial(pos, image(), options);
            }
        }
        Ok(())
    }

    /// Drops textures that no mesh uses any more, not even one that is shown again.
    pub(crate) fn free(&mut self, ids: &[u64]) {
        for id in ids {
            self.images.remove(id);
        }
    }

    /// Turns a primitive into a mesh and its clip rectangle, moved by `offset`.
    ///
    /// Returns `None` for one with a coordinate that is not a number, which cannot be shown.
    pub(crate) fn mesh(
        &self,
        primitive: &Primitive,
        offset: Vec2,
    ) -> Result<Option<(Rect, Arc<Mesh>)>, PaintError> {
        let id = primitive.texture_id;
        let texture = if id & CANVAS_BIT == 0 {
            self.images.get(&id).map(TextureHandle::id)
        } else {
            self.canvases.get(&(id & !CANVAS_BIT)).copied()
        };
        let texture = texture.ok_or(PaintError::UnknownTexture { id })?;
        let (vertices, rest) = primitive.vertices.as_chunks::<VERTEX_SIZE>();
        if !rest.is_empty() {
            return Err(PaintError::VertexBytes {
                bytes: primitive.vertices.len(),
            });
        }
        let indices = &primitive.indices;
        if !indices.len().is_multiple_of(3) {
            return Err(PaintError::IndexCount {
                count: indices.len(),
            });
        }
        let in_range =
            |index: &u32| usize::try_from(*index).is_ok_and(|index| index < vertices.len());
        if let Some(index) = indices.iter().find(|index| !in_range(index)) {
            return Err(PaintError::IndexRange {
                index: *index,
                vertices: vertices.len(),
            });
        }

        let [min_x, min_y, max_x, max_y] = primitive.clip_rect;
        // Infinite is fine here: the caller cuts the rectangle to the panel.
        if primitive.clip_rect.iter().any(|value| value.is_nan()) {
            return Ok(None);
        }
        let clip_rect = Rect::from_min_max(pos2(min_x, min_y), pos2(max_x, max_y));
        let mut mesh = Mesh::with_texture(texture);
        mesh.indices.clone_from(indices);
        mesh.vertices.reserve(vertices.len());
        for bytes in vertices {
            let Vertex { pos, uv, rgba } = Vertex::from_le_bytes(bytes);
            if pos.iter().chain(&uv).any(|value| !value.is_finite()) {
                return Ok(None);
            }
            let [r, g, b, a] = rgba;
            mesh.vertices.push(EguiVertex {
                pos: pos2(pos[0], pos[1]) + offset,
                uv: uv.into(),
                color: Color32::from_rgba_premultiplied(r, g, b, a),
            });
        }
        Ok(Some((clip_rect.translate(offset), Arc::new(mesh))))
    }
}

fn to_usize(xy: [u32; 2]) -> Option<[usize; 2]> {
    let [x, y] = xy;
    Some([usize::try_from(x).ok()?, usize::try_from(y).ok()?])
}

fn texture_options(options: TextureOptions) -> textures::TextureOptions {
    let filter = |filter| match filter {
        TextureFilter::Nearest => textures::TextureFilter::Nearest,
        TextureFilter::Linear => textures::TextureFilter::Linear,
    };
    textures::TextureOptions {
        magnification: filter(options.magnification),
        minification: filter(options.minification),
        wrap_mode: match options.wrap {
            TextureWrap::ClampToEdge => textures::TextureWrapMode::ClampToEdge,
            TextureWrap::Repeat => textures::TextureWrapMode::Repeat,
            TextureWrap::MirroredRepeat => textures::TextureWrapMode::MirroredRepeat,
        },
        mipmap_mode: options.mipmap.map(filter),
    }
}

/// Unknown values give the default arrow.
pub(crate) fn cursor_icon(code: u8) -> CursorIcon {
    CURSORS
        .iter()
        .find(|(known, _)| *known == code)
        .map_or(CursorIcon::Default, |(_, icon)| *icon)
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

#[cfg(test)]
#[path = "paint_tests.rs"]
mod paint_tests;
