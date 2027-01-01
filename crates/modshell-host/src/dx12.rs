//! Shares the shell's Direct3D 12 device with modules.

use std::ffi::c_void;

use egui_wgpu::wgpu;
use modshell_abi::{Canvas, backend};
use wgpu::hal::dx12::Api as Dx12;
use windows::core::Interface;

use crate::canvas::SIZE;

/// Describes the texture for modules. `None` if the renderer does not use Direct3D 12.
pub(crate) fn canvas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Option<Canvas> {
    // SAFETY: the three objects are only looked at here, and not released. A module may use them while it
    // runs, and the shell keeps them for longer than that.
    let (raw_device, raw_queue, raw_texture) = unsafe {
        (
            pointer(device.as_hal::<Dx12>()?.raw_device()),
            pointer(queue.as_hal::<Dx12>()?.as_raw()),
            pointer(texture.as_hal::<Dx12>()?.raw_resource()),
        )
    };
    Some(Canvas {
        size: SIZE,
        backend: backend::DX12,
        width: texture.width(),
        height: texture.height(),
        device: raw_device,
        queue: raw_queue,
        texture: raw_texture,
    })
}

/// The COM pointer. This does not count as a reference.
fn pointer(object: &impl Interface) -> *mut c_void {
    object.as_raw()
}
