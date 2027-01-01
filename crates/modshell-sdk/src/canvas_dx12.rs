//! Wraps what the shell shares on Direct3D 12.

use std::iter;

use modshell_abi::{Canvas as RawCanvas, backend};
use wgpu::hal::dx12::{self, Api as Dx12};
use windows::Win32::Graphics::Direct3D12::{ID3D12CommandQueue, ID3D12Device, ID3D12Resource};
use windows::core::Interface;

use super::Gpu;
use crate::wgpu;

/// Wraps the shell's device and queue.
///
/// # Safety
///
/// `raw` was filled in by the host during the running call.
pub(super) unsafe fn open(raw: &RawCanvas) -> Option<Gpu> {
    if raw.backend != backend::DX12 {
        return None;
    }
    // SAFETY: for this backend, they are a device and a queue, or null. The host keeps them for the whole
    // call, and the clones are references of their own.
    let (device, queue) = unsafe {
        (
            ID3D12Device::from_raw_borrowed(&raw.device)?.clone(),
            ID3D12CommandQueue::from_raw_borrowed(&raw.queue)?.clone(),
        )
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        // In debug builds, the default turns on the debug layer of Direct3D. Doing that while there is a
        // device removes the device, which is the shell's.
        flags: wgpu::InstanceFlags::empty(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    // A computer can have several GPUs.
    // SAFETY: the device is valid, as above.
    let luid = unsafe { device.GetAdapterLuid() };
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
    let adapter = adapters.into_iter().find(|adapter| {
        // SAFETY: the adapter is only looked at.
        let description = unsafe {
            let adapter = adapter.as_hal::<Dx12>();
            adapter.and_then(|adapter| adapter.raw_adapter().GetDesc().ok())
        };
        description.is_some_and(|description| description.AdapterLuid == luid)
    })?;
    let descriptor = wgpu::DeviceDescriptor {
        label: Some("the shell's device"),
        required_limits: adapter.limits(),
        // Each module reserves memory of its own, and the default is at least 128 MB.
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..wgpu::DeviceDescriptor::default()
    };
    // SAFETY: the device was made from this adapter, by the Direct3D of the system. No features are asked
    // for, and the limits are those of the adapter.
    let open = unsafe {
        adapter.as_hal::<Dx12>()?.device_from_raw(
            device,
            queue,
            descriptor.required_features,
            &descriptor.required_limits,
            &descriptor.memory_hints,
        )
    };
    let open = open.ok()?;
    // SAFETY: `open` was made for this adapter, with the features and limits of the descriptor.
    let opened = unsafe { adapter.create_device_from_hal(open, &descriptor) };
    let (device, queue) = opened.ok()?;
    Some(Gpu { device, queue })
}

/// Wraps the shell's texture. This is cheap enough to do in every frame.
///
/// # Safety
///
/// `raw` was filled in by the host during the running call, and `device` wraps the device in it. The texture is
/// not wrapped already, since each wrapper keeps track of the state by itself.
pub(super) unsafe fn texture(device: &wgpu::Device, raw: &RawCanvas) -> Option<wgpu::Texture> {
    if raw.backend != backend::DX12 {
        return None;
    }
    // SAFETY: for this backend, it is a texture or null. The clone is a reference of its own.
    let resource = unsafe { ID3D12Resource::from_raw_borrowed(&raw.texture) }?.clone();
    let descriptor = super::descriptor(raw);
    // SAFETY: the contract says that the texture is like this.
    let texture = unsafe {
        dx12::Device::texture_from_raw(
            resource,
            descriptor.format,
            descriptor.dimension,
            descriptor.size,
            descriptor.mip_level_count,
            descriptor.sample_count,
            None,
        )
    };
    // SAFETY: the texture belongs to this device and is as described. The contract says that it has defined
    // contents and is in this state.
    Some(unsafe {
        device.create_texture_from_hal::<Dx12>(
            texture,
            &descriptor,
            wgpu::TextureUses::RESOURCE,
            true,
        )
    })
}

/// Puts the textures into the state in which the shell expects them. They can't be used after that, since the
/// shell may use their memory for something else. wgpu then reports an error instead.
pub(super) fn give_back(gpu: &Gpu, textures: &[wgpu::Texture]) {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.transition_resources(
        iter::empty(),
        textures.iter().map(|texture| wgpu::TextureTransition {
            texture,
            selector: None,
            state: wgpu::TextureUses::RESOURCE,
        }),
    );
    gpu.queue.submit([encoder.finish()]);
    for texture in textures {
        texture.destroy();
    }
}
