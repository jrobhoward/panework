use std::ffi::{c_char, c_void};
use std::{ptr, slice};

use crate::{ABI_VERSION, AbiError};

/// Return codes of the functions in [`HostApi`].
pub mod status {
    /// The call worked.
    pub const OK: i32 = 0;
    /// No such service, method, command or panel.
    pub const NOT_FOUND: i32 = 1;
    /// The target is already running further up the call stack.
    pub const BUSY: i32 = 2;
    /// The call did not come from the UI thread.
    pub const WRONG_THREAD: i32 = 3;
    /// The module that provides the service failed.
    pub const PROVIDER_FAILED: i32 = 4;
    /// Something went wrong in the host.
    pub const INTERNAL: i32 = 5;
    /// The command needs a kind of item that is not selected.
    pub const NOT_SELECTED: i32 = 6;
    /// The shell runs on a system or renderer that can't do this.
    pub const UNAVAILABLE: i32 = 7;
}

/// Receives data from a host function.
///
/// The host calls it with the `sink_ctx` it was given. `data` points to `len` bytes that belong to the
/// host and are valid only during the call, so the sink copies them. A sink must not unwind.
pub type Sink = unsafe extern "C" fn(sink_ctx: *mut c_void, data: *const u8, len: usize);

/// Values of [`Canvas::backend`].
pub mod backend {
    /// The handles are an `id<MTLDevice>`, an `id<MTLCommandQueue>` and an `id<MTLTexture>`. To use them for
    /// longer than the call, the module retains them.
    pub const METAL: u32 = 1;
    /// The handles are a pointer to a [`VulkanDevice`](super::VulkanDevice), a `VkQueue` and a `VkImage`.
    ///
    /// The first two stay valid until the process exits. The image does not, and nothing can retain it. Work
    /// that was submitted before the module returned may still use it.
    ///
    /// The image is in the layout `VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL`, and the module has to leave it
    /// in that layout, with what it drew visible to fragment shaders. If the module fails, the host does not
    /// use the image again.
    ///
    /// Only one thread at a time may use the queue, so the module submits to it only on the UI thread, while
    /// it handles a message of the host.
    pub const VULKAN: u32 = 2;
    /// The handles are an `ID3D12Device`, an `ID3D12CommandQueue` for all kinds of work, and an `ID3D12Resource`.
    /// To use the first two for longer than the call, the module adds references to them.
    ///
    /// A reference to the texture does not keep its memory, which the host may use for something else later. Work
    /// that was submitted before the module returned may still use it.
    ///
    /// The texture is in the states `D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE` and
    /// `D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE`, and the module has to leave it in both. If the module
    /// fails, the host does not use the texture again.
    ///
    /// The module must not turn on the debug layer of Direct3D, since that removes the host's device.
    pub const DX12: u32 = 3;
}

/// A texture of the host that a module draws into, and what it needs for that.
///
/// The texture has the format RGBA with 8 bits each, not sRGB, with premultiplied alpha. It has one mipmap
/// level and one sample, and can be drawn to and sampled. It has defined contents from the start, and keeps
/// them for as long as the canvas exists.
///
/// The handles are valid until the module returns to the host. [`backend`] says more about each kind.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Canvas {
    /// Size of this struct in bytes. The module sets it before the call.
    pub size: u32,
    /// A value from [`backend`], which says what the handles are.
    pub backend: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The device that the host draws with.
    pub device: *mut c_void,
    /// The host's queue. Work that is submitted before the module returns is done before the host uses the
    /// texture.
    pub queue: *mut c_void,
    /// The texture.
    pub texture: *mut c_void,
}

/// What a module needs to use the host's Vulkan device: see [`backend::VULKAN`].
///
/// Everything in it stays valid and unchanged until the process exits. The module destroys none of it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VulkanDevice {
    /// Size of the host's struct in bytes. New fields are only ever added at the end.
    pub size: u32,
    /// The version of Vulkan that the loader has, as from `vkEnumerateInstanceVersion`.
    pub instance_version: u32,
    /// Queue family of the host's queue.
    pub queue_family: u32,
    /// Index of the host's queue in its family.
    pub queue_index: u32,
    /// `vkGetInstanceProcAddr` of the loader that the host uses. All other functions can be found with it.
    pub get_instance_proc_addr: GetInstanceProcAddr,
    /// The `VkInstance`.
    pub instance: *mut c_void,
    /// The `VkPhysicalDevice`.
    pub physical_device: *mut c_void,
    /// The `VkDevice`.
    pub device: *mut c_void,
    /// Names of the enabled instance extensions, which end with a zero byte.
    pub instance_extensions: *const *const c_char,
    /// How many there are.
    pub instance_extension_count: usize,
    /// Names of the enabled device extensions, which end with a zero byte.
    pub device_extensions: *const *const c_char,
    /// How many there are.
    pub device_extension_count: usize,
}

/// The type of `vkGetInstanceProcAddr`. The first parameter is a `VkInstance` or null.
pub type GetInstanceProcAddr = unsafe extern "system" fn(
    instance: *mut c_void,
    name: *const c_char,
) -> Option<unsafe extern "system" fn()>;

/// Set in [`Primitive::texture_id`](crate::Primitive::texture_id) if the rest of it is the ID of a canvas.
pub const CANVAS_BIT: u64 = 1 << 63;

/// Functions a module can call in the host.
///
/// The host sends the bytes of this table with [`ATTACH`](crate::message::ATTACH). New functions are
/// only ever added at the end, and existing fields never change.
///
/// All functions except `request_repaint` must be called on the UI thread. They return a code from
/// [`status`].
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct HostApi {
    /// Size of the host's table in bytes: [`HostApi::SIZE`] as the host was built.
    pub size: u32,
    /// The host's [`ABI_VERSION`].
    pub abi: u32,
    /// Identifies the calling module. Passed to every function. Valid until the process exits.
    pub ctx: *mut c_void,
    /// Calls a service in another module. `request` points to `len` bytes holding an encoded
    /// [`ServiceRequest`](crate::message::ServiceRequest). The response goes to `sink`.
    pub call_service: unsafe extern "C" fn(
        ctx: *mut c_void,
        request: *const u8,
        len: usize,
        sink: Sink,
        sink_ctx: *mut c_void,
    ) -> i32,
    /// Runs a command. `id` points to `len` bytes of UTF-8.
    pub run_command: unsafe extern "C" fn(ctx: *mut c_void, id: *const u8, len: usize) -> i32,
    /// Asks for the module's panels to be drawn again. Can be called on any thread.
    pub request_repaint: unsafe extern "C" fn(ctx: *mut c_void),
    /// Reports that what a service of the calling module returns has changed. `service` points to `len`
    /// bytes of UTF-8. The modules that use it are told after the frame, with
    /// [`SERVICE_CHANGED`](crate::message::SERVICE_CHANGED).
    pub service_changed:
        unsafe extern "C" fn(ctx: *mut c_void, service: *const u8, len: usize) -> i32,
    /// Replaces the selection that all modules share. `selection` points to `len` bytes holding an
    /// encoded [`Selection`](crate::message::Selection). The other modules are told after the frame, with
    /// [`SELECTION_CHANGED`](crate::message::SELECTION_CHANGED). An empty selection from a module that did
    /// not make the current one changes nothing.
    pub set_selection:
        unsafe extern "C" fn(ctx: *mut c_void, selection: *const u8, len: usize) -> i32,
    /// Starts to drag something out of the panel that is being drawn. `drag` points to `len` bytes holding
    /// an encoded [`DragStart`](crate::message::DragStart). [`DRAG_ENDED`](crate::message::DRAG_ENDED)
    /// tells how it ended.
    pub start_drag: unsafe extern "C" fn(ctx: *mut c_void, drag: *const u8, len: usize) -> i32,
    /// Accepts what the last [`DRAG`](crate::message::DRAG) offered, or takes what it dropped. Called while
    /// the panel is drawn.
    pub accept_drop: unsafe extern "C" fn(ctx: *mut c_void) -> i32,
    /// Gets a canvas for the panel that is being drawn, and fills in `canvas`. The module picks the `id`,
    /// which is unique within the panel and leaves [`CANVAS_BIT`] free. The size is in pixels.
    ///
    /// The same ID and size give the same texture as in the last frame. A canvas that is not asked for while
    /// its panel is drawn is dropped.
    pub canvas: unsafe extern "C" fn(
        ctx: *mut c_void,
        id: u64,
        width: u32,
        height: u32,
        canvas: *mut Canvas,
    ) -> i32,
    /// Opens another copy of a panel that can exist several times, and shows it after the frame. `id` points
    /// to `len` bytes of UTF-8: the ID from the manifest of the calling module. The ID of the copy goes to
    /// `sink`, as UTF-8. It is the one from the manifest with a number, such as `trend.chart#2`.
    pub open_panel: unsafe extern "C" fn(
        ctx: *mut c_void,
        id: *const u8,
        len: usize,
        sink: Sink,
        sink_ctx: *mut c_void,
    ) -> i32,
    /// Shows a panel or a page of the calling module after the frame. A panel gets the keyboard focus. `id`
    /// points to `len` bytes of UTF-8. A copy of a panel has to be open already.
    pub show_panel: unsafe extern "C" fn(ctx: *mut c_void, id: *const u8, len: usize) -> i32,
    /// Sets the title of a panel of the calling module, and whether it has changes that are not saved.
    /// `state` points to `len` bytes holding an encoded [`PanelState`](crate::message::PanelState). A copy has
    /// to be open.
    pub set_panel: unsafe extern "C" fn(ctx: *mut c_void, state: *const u8, len: usize) -> i32,
    /// Asks a service that can answer later. `request` points to `len` bytes holding an encoded
    /// [`ServiceRequest`](crate::message::ServiceRequest). The ID of the request is written to `id`. The provider
    /// gets it after the frame, and the answer comes with [`message::ANSWER`](crate::message::ANSWER).
    pub request_service:
        unsafe extern "C" fn(ctx: *mut c_void, request: *const u8, len: usize, id: *mut u64) -> i32,
    /// Answers a request that came with [`message::REQUEST`](crate::message::REQUEST). `answer` points to `len`
    /// bytes holding an encoded [`Answer`](crate::message::Answer). `NOT_FOUND` if nobody waits for it any more.
    pub answer: unsafe extern "C" fn(ctx: *mut c_void, answer: *const u8, len: usize) -> i32,
    // Only ever append new functions here.
}

// `as_bytes` relies on this: two `u32` and fourteen pointers leave no room for padding.
const _: () = assert!(size_of::<HostApi>() == 8 + size_of::<[usize; 14]>());

impl HostApi {
    /// Size of this version's table in bytes, for the `size` field.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the assertion above keeps the size far below u32::MAX"
    )]
    pub const SIZE: u32 = size_of::<Self>() as u32;

    /// The table as bytes, for sending with [`ATTACH`](crate::message::ATTACH).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: the pointer comes from `self`, which stays borrowed for as long as the slice lives.
        // The type has no padding (asserted above), so all of its bytes are initialized.
        unsafe { slice::from_raw_parts(ptr::from_ref(self).cast::<u8>(), size_of::<Self>()) }
    }

    /// Copies the table out of the bytes received with [`ATTACH`](crate::message::ATTACH).
    ///
    /// The bytes need no alignment. A newer host can send a larger table: the extra functions are
    /// ignored. The `size` of the result is the host's.
    ///
    /// # Errors
    ///
    /// Returns [`AbiError::AbiVersion`] if the host uses another version, and
    /// [`AbiError::HostApiSize`] if the table is smaller than this version's or was cut short.
    ///
    /// # Safety
    ///
    /// If `bytes` starts with a matching size and version, the rest must come from a valid `HostApi`.
    /// The function pointers cannot be checked.
    pub unsafe fn from_bytes(bytes: &[u8]) -> Result<Self, AbiError> {
        let (Some(size), Some(abi)) = (read_u32(bytes, 0), read_u32(bytes, 4)) else {
            return Err(AbiError::HostApiSize {
                expected: size_of::<Self>(),
                actual: bytes.len(),
            });
        };
        // First, because the size means nothing if the version differs.
        if abi != ABI_VERSION {
            return Err(AbiError::AbiVersion {
                expected: ABI_VERSION,
                actual: abi,
            });
        }
        if size < Self::SIZE {
            return Err(AbiError::HostApiSize {
                expected: size_of::<Self>(),
                actual: size as usize,
            });
        }
        if bytes.len() < size as usize {
            return Err(AbiError::HostApiSize {
                expected: size as usize,
                actual: bytes.len(),
            });
        }
        // SAFETY: `bytes` holds at least `size_of::<Self>()` bytes, checked above, and the read allows
        // any alignment. The caller guarantees that they come from a valid table, so the function
        // pointers are not null.
        Ok(unsafe { ptr::read_unaligned(bytes.as_ptr().cast::<Self>()) })
    }
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    Some(u32::from_ne_bytes(field.try_into().ok()?))
}

#[cfg(test)]
#[path = "host_api_tests.rs"]
mod host_api_tests;
