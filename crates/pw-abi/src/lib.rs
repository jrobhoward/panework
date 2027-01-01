//! The contract between the panework shell and its modules.
//!
//! Only the bytes and `#[repr(C)]` types defined here cross the module boundary. This crate does not
//! depend on egui, so the shell and each module can use different egui versions.
//!
//! Messages are encoded with `postcard`, which is not self-describing: adding, removing or reordering
//! a field or an enum variant changes the format, and so needs a new [`ABI_VERSION`].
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

pub use codec::{decode, encode};
pub use error::AbiError;
pub use frame::{
    FrameIn, FrameOut, ImeArea, Primitive, TextureFilter, TextureOptions, TexturePatch,
    TextureWrap, UiEvent, VERTEX_SIZE, Vertex, button, modifier, scroll_unit,
};
pub use host_api::{
    CANVAS_BIT, Canvas, GetInstanceProcAddr, HostApi, Sink, VulkanDevice, backend, status,
};

/// Number of the current contract. It changes only when a change breaks existing modules.
pub const ABI_VERSION: u32 = 1;
