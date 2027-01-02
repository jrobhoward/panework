//! The contract between the panework shell and its modules.
//!
//! Only the bytes and `#[repr(C)]` types defined here cross the module boundary. This crate does not
//! depend on egui, so the shell and each module can use different egui versions.
//!
//! Messages are encoded with `postcard`, which is not self-describing: removing or reordering a field or an enum variant
//! changes the format, and so needs a new [`ABI_VERSION`]. So does a new field in what a module sends.
//!
//! Three things can be added without that, since older modules cope with them:
//!
//! - a message, which an older module refuses,
//! - a field at the end of a message from the shell, or of an event in it, since modules read them with
//!   [`decode_known`]. A module that is built with the field can't read what an older shell sends. So [`HostApi`] has to
//!   grow too, which makes the module refuse that shell,
//! - a kind of event in [`FrameIn`], or of output in [`FrameOut`]: each is encoded on its own, and the receiver leaves
//!   out those that it can't read.
//!
//! Decoding checks only that a message is well formed. Indices, sizes, texture IDs and numbers such as
//! NaN are not checked: the receiver has to do that before using them.

mod codec;
pub mod commands;
pub mod cursor;
pub mod dialogs;
mod error;
mod frame;
mod host_api;
pub mod menus;
pub mod message;
pub mod status_line;

pub use codec::{decode, decode_known, encode};
pub use error::AbiError;
pub use frame::{
    FrameIn, FrameOut, ImeArea, Primitive, TextureFilter, TextureOptions, TexturePatch,
    TextureWrap, UiEvent, UiOutput, VERTEX_SIZE, Vertex, button, ime_purpose, modifier,
    scroll_source, scroll_unit, touch_phase,
};
pub use host_api::{
    CANVAS_BIT, Canvas, GetInstanceProcAddr, HostApi, Sink, VulkanDevice, backend, status,
};

/// Number of the current contract. It changes only when a change breaks existing modules.
pub const ABI_VERSION: u32 = 2;
