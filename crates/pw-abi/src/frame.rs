use serde::{Deserialize, Serialize};

use crate::{decode_known, encode};

/// Bits of the `modifiers` fields.
pub mod modifier {
    /// Alt, or Option on macOS.
    pub const ALT: u8 = 1;
    /// Control.
    pub const CTRL: u8 = 1 << 1;
    /// Shift.
    pub const SHIFT: u8 = 1 << 2;
    /// The Command key on macOS. Never set on other systems.
    pub const MAC_CMD: u8 = 1 << 3;
    /// The main shortcut key: Command on macOS, Control elsewhere. Set in addition to that key's bit.
    pub const COMMAND: u8 = 1 << 4;
}

/// Values of [`UiEvent::PointerButton`]'s `button`. Receivers ignore events with other values.
pub mod button {
    /// Usually the left button.
    pub const PRIMARY: u8 = 0;
    /// Usually the right button.
    pub const SECONDARY: u8 = 1;
    /// Usually the wheel.
    pub const MIDDLE: u8 = 2;
    /// First extra button, often "back".
    pub const EXTRA1: u8 = 3;
    /// Second extra button, often "forward".
    pub const EXTRA2: u8 = 4;
}

/// Values of [`UiEvent::Scroll`]'s `unit`. Receivers ignore events with other values.
pub mod scroll_unit {
    /// Logical points.
    pub const POINT: u8 = 0;
    /// Lines of text.
    pub const LINE: u8 = 1;
    /// Pages.
    pub const PAGE: u8 = 2;
}

/// Values of [`UiEvent::Scroll`]'s `source`. Others count as unknown.
pub mod scroll_source {
    /// The system doesn't say.
    pub const UNKNOWN: u8 = 0;
    /// A wheel that turns step by step.
    pub const WHEEL: u8 = 1;
    /// Fingers on a touchpad.
    pub const TRACKPAD: u8 = 2;
    /// Nothing any more: it goes on by itself after the fingers were lifted.
    pub const MOMENTUM: u8 = 3;
}

/// Values of [`ImeArea`]'s `purpose`. Others count as normal.
pub mod ime_purpose {
    /// Any text.
    pub const NORMAL: u8 = 0;
    /// A password, which an input method should not remember.
    pub const PASSWORD: u8 = 1;
    /// Commands.
    pub const TERMINAL: u8 = 2;
}

/// Values of `phase` in [`UiEvent::Touch`] and [`UiEvent::Scroll`]. Receivers ignore events with other values. A wheel
/// that turns step by step only has [`MOVE`](touch_phase::MOVE).
pub mod touch_phase {
    /// It was put down.
    pub const START: u8 = 0;
    /// It moved, or presses with another force.
    pub const MOVE: u8 = 1;
    /// It was lifted.
    pub const END: u8 = 2;
    /// The system has taken it away, for example for a gesture of its own.
    pub const CANCEL: u8 = 3;
}

/// What a module needs to draw one frame of one panel. Lengths are in logical points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameIn {
    /// ID of the panel, from the module's manifest.
    pub panel_id: String,
    /// Width and height of the panel.
    pub size: [f32; 2],
    /// Physical pixels per logical point.
    pub pixels_per_point: f32,
    /// Seconds since some fixed moment. Never goes backwards.
    pub time: f64,
    /// Whether the panel has the keyboard focus.
    pub focused: bool,
    /// Whether the shell uses a dark theme.
    pub dark_mode: bool,
    /// Modifier keys held now, as bits from [`modifier`].
    pub modifiers: u8,
    /// Largest texture width or height the host accepts, in pixels.
    pub max_texture_side: u32,
    /// Input since the panel's last frame, oldest first. Events that the receiver can't read are missing.
    #[serde(with = "one_by_one")]
    pub events: Vec<UiEvent>,
}

/// One input event. Positions are in logical points from the panel's top-left corner.
///
/// New kinds and new fields can be added at the end. Everything else is an ABI change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::exhaustive_enums,
    reason = "only the SDK reads it, and a module that is older than an event never sees it"
)]
pub enum UiEvent {
    /// The pointer moved to a position.
    PointerMoved([f32; 2]),
    /// The pointer left the panel.
    PointerGone,
    /// A pointer button was pressed or released.
    PointerButton {
        /// Where the pointer was.
        pos: [f32; 2],
        /// A value from [`button`].
        button: u8,
        /// True for a press, false for a release.
        pressed: bool,
        /// Bits from [`modifier`].
        modifiers: u8,
    },
    /// The wheel or touchpad scrolled.
    Scroll {
        /// Horizontal and vertical distance.
        delta: [f32; 2],
        /// A value from [`scroll_unit`].
        unit: u8,
        /// Bits from [`modifier`].
        modifiers: u8,
        /// Whether it begins, goes on or ends: a value from [`touch_phase`].
        phase: u8,
        /// A value from [`scroll_source`].
        source: u8,
    },
    /// A key was pressed or released.
    Key {
        /// Name of the key, since key numbers differ between egui versions.
        key: String,
        /// True for a press, false for a release.
        pressed: bool,
        /// Whether the press comes from holding the key down.
        repeat: bool,
        /// Bits from [`modifier`].
        modifiers: u8,
        /// Name of the key that is in this place on an English keyboard, if it is known. Shortcuts can go by the place, for
        /// example with Cyrillic letters.
        physical: Option<String>,
    },
    /// Text was typed.
    Text(String),
    /// The user asked to copy.
    Copy,
    /// The user asked to cut.
    Cut,
    /// The user pasted this text.
    Paste(String),
    /// The input method's unfinished text changed.
    ImePreedit {
        /// The whole unfinished text.
        text: String,
        /// Start and end of the part that is being converted, in characters. Or the cursor, if both are the same.
        active: Option<[u32; 2]>,
    },
    /// The input method finished this text.
    ImeCommit(String),
    /// A finger on a touch screen. A panel gets all events of the fingers that were put down in it, also when they leave
    /// it. The first finger on the screen moves the pointer as well, and presses its primary button.
    Touch {
        /// Tells touch screens apart.
        device: u64,
        /// Tells fingers apart while they are down.
        id: u64,
        /// A value from [`touch_phase`].
        phase: u8,
        /// Where the finger is.
        pos: [f32; 2],
        /// From 0 to 1, if the device knows it.
        force: Option<f32>,
    },
    /// Two fingers on a touchpad were moved apart or together. Above 1 is larger. For a touch screen, there are only the
    /// fingers.
    Zoom(f32),
    /// Two fingers on a touchpad were turned, by this many radians. Above 0 is clockwise.
    Rotate(f32),
}

/// Encodes each item of a list as bytes of its own, so that the receiver can skip those that came after it was built.
mod one_by_one {
    use serde::de::{Deserialize, Deserializer};
    use serde::ser::{Error, Serialize, SerializeSeq, Serializer};
    use serde_bytes::Bytes;

    use super::{decode_known, encode};

    pub(super) fn serialize<T: Serialize, S: Serializer>(
        items: &[T],
        to: S,
    ) -> Result<S::Ok, S::Error> {
        let mut list = to.serialize_seq(Some(items.len()))?;
        for item in items {
            let item = encode(item).map_err(S::Error::custom)?;
            list.serialize_element(Bytes::new(&item))?;
        }
        list.end()
    }

    pub(super) fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        from: D,
    ) -> Result<Vec<T>, D::Error> {
        let items = Vec::<&Bytes>::deserialize(from)?.into_iter();
        Ok(items.filter_map(|item| decode_known(item).ok()).collect())
    }
}

/// Encodes numbers as four bytes each, little-endian. `postcard` would take one to five, and much longer to do it: a chart
/// has many thousands of them in every frame.
mod plain_bytes {
    use serde::de::{Deserialize, Deserializer, Error};
    use serde::ser::Serializer;
    use serde_bytes::Bytes;

    pub(super) fn serialize<S: Serializer>(numbers: &[u32], to: S) -> Result<S::Ok, S::Error> {
        let mut bytes = Vec::with_capacity(size_of_val(numbers));
        for number in numbers {
            bytes.extend_from_slice(&number.to_le_bytes());
        }
        to.serialize_bytes(&bytes)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u32>, D::Error> {
        let (numbers, rest) = <&Bytes>::deserialize(from)?.as_chunks();
        if !rest.is_empty() {
            return Err(D::Error::custom("part of a number is missing"));
        }
        Ok(numbers.iter().copied().map(u32::from_le_bytes).collect())
    }
}

/// What a module drew. Rectangles are `[min_x, min_y, max_x, max_y]`, in logical points from the
/// panel's top-left corner.
///
/// Never discard one: its texture patches build on those of earlier frames.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameOut {
    /// Textures to create or change before painting, in order.
    pub textures_set: Vec<TexturePatch>,
    /// IDs of textures to drop after painting.
    pub textures_free: Vec<u64>,
    /// Meshes to paint, in order.
    pub primitives: Vec<Primitive>,
    /// Pointer shape, a value from [`cursor`](crate::cursor).
    pub cursor: u8,
    /// Where text is being edited, if an input method should be active.
    pub ime: Option<ImeArea>,
    /// Milliseconds until the panel wants to be drawn again. `None` means no repaint is needed.
    pub repaint_after_ms: Option<u64>,
    /// What else the shell should do. Entries that the receiver can't read are missing.
    #[serde(with = "one_by_one")]
    pub outputs: Vec<UiOutput>,
}

/// Something that a panel asks of the shell, besides its picture.
///
/// New kinds and new fields can be added at the end. Everything else is an ABI change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::exhaustive_enums,
    reason = "only the shell reads it, and a shell that is older than a kind never sees it"
)]
pub enum UiOutput {
    /// Put this text on the clipboard.
    CopyText(String),
    /// Open this address, which the user clicked.
    OpenUrl(String),
    /// Give these keys to the panel while it has the keyboard focus, until its next frame. Without that, the shell uses
    /// them as shortcuts. They are written as in a manifest, such as `Mod+F`. Older shells skip this.
    TakeKeys(Vec<String>),
}

/// A whole texture, or a rectangle within an existing one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexturePatch {
    /// ID of the texture, unique within one panel of one module.
    pub id: u64,
    /// Where the pixels go, in pixels. `None` replaces the whole texture.
    pub pos: Option<[u32; 2]>,
    /// Width and height of the pixels sent.
    pub size: [u32; 2],
    /// How to sample the texture.
    pub options: TextureOptions,
    /// Premultiplied RGBA, 4 bytes per pixel, row by row from the top.
    #[serde(with = "serde_bytes")]
    pub rgba: Vec<u8>,
}

/// How a texture is sampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureOptions {
    /// Filter used when the texture is enlarged.
    pub magnification: TextureFilter,
    /// Filter used when the texture is shrunk.
    pub minification: TextureFilter,
    /// What happens outside the texture.
    pub wrap: TextureWrap,
    /// Filter between mipmap levels. `None` means no mipmaps.
    pub mipmap: Option<TextureFilter>,
}

/// How to pick a colour between pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::exhaustive_enums,
    reason = "a new variant changes the wire format, so it is an ABI change in any case"
)]
pub enum TextureFilter {
    /// Take the nearest pixel.
    Nearest,
    /// Blend the nearest pixels.
    Linear,
}

/// What to show outside a texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::exhaustive_enums,
    reason = "a new variant changes the wire format, so it is an ABI change in any case"
)]
pub enum TextureWrap {
    /// Extend the edge pixels.
    ClampToEdge,
    /// Repeat the texture.
    Repeat,
    /// Repeat the texture, mirrored every other time.
    MirroredRepeat,
}

/// One mesh of textured triangles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Primitive {
    /// Nothing is painted outside this rectangle.
    pub clip_rect: [f32; 4],
    /// ID of the texture, or of a canvas with [`CANVAS_BIT`](crate::CANVAS_BIT).
    pub texture_id: u64,
    /// Three vertex numbers per triangle.
    #[serde(with = "plain_bytes")]
    pub indices: Vec<u32>,
    /// Vertices of [`VERTEX_SIZE`] bytes each. See [`Vertex::to_le_bytes`].
    #[serde(with = "serde_bytes")]
    pub vertices: Vec<u8>,
}

/// Where text is being edited, for placing an input method's candidate window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImeArea {
    /// The text field.
    pub rect: [f32; 4],
    /// The text cursor.
    pub cursor_rect: [f32; 4],
    /// A value from [`ime_purpose`].
    pub purpose: u8,
    /// Whether the input method should give up its unfinished text, since the cursor is elsewhere now.
    pub interrupt: bool,
}

/// Bytes per vertex in [`Primitive::vertices`].
pub const VERTEX_SIZE: usize = 20;

/// One corner of a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    /// Position in logical points from the panel's top-left corner.
    pub pos: [f32; 2],
    /// Position in the texture, from 0 to 1.
    pub uv: [f32; 2],
    /// Premultiplied RGBA.
    pub rgba: [u8; 4],
}

impl Vertex {
    /// Lays the vertex out as `x, y, u, v` in little-endian `f32`, then `r, g, b, a`.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; VERTEX_SIZE] {
        let mut bytes = [0; VERTEX_SIZE];
        let floats = [self.pos[0], self.pos[1], self.uv[0], self.uv[1]];
        for (target, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(floats) {
            *target = value.to_le_bytes();
        }
        bytes[16..].copy_from_slice(&self.rgba);
        bytes
    }

    /// Reads a vertex written by [`Vertex::to_le_bytes`]. The numbers can be NaN or infinite.
    #[must_use]
    pub fn from_le_bytes(bytes: &[u8; VERTEX_SIZE]) -> Self {
        let float = |at: usize| {
            f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        Self {
            pos: [float(0), float(4)],
            uv: [float(8), float(12)],
            rgba: [bytes[16], bytes[17], bytes[18], bytes[19]],
        }
    }
}
