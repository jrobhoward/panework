//! Wraps what the shell shares on Vulkan.

use std::ffi::{CStr, c_char, c_void};
use std::{iter, mem};

use ash::vk::{self, Handle};
use modshell_abi::{Canvas as RawCanvas, GetInstanceProcAddr, VulkanDevice, backend};
use wgpu::hal::vulkan::{self, Api as Vulkan};
use wgpu::hal::{MemoryFlags, TextureDescriptor};

use super::Gpu;
use crate::wgpu;

/// Wraps the shell's device and queue.
///
/// wgpu takes from the graphics card what a device can do, and not from the device. The shell's wgpu may be
/// older and have turned on less. Without optional features, and from Vulkan 1.3 on, wgpu 30 and 31 turn on
/// the same, except for `depthBiasClamp`. Before 1.3, wgpu 31 relies on extensions that wgpu 30 does not turn
/// on, so such cards are refused. This has to be looked at again when either version changes.
///
/// # Safety
///
/// `raw` was filled in by the host during the running call.
pub(super) unsafe fn open(raw: &RawCanvas) -> Option<Gpu> {
    if raw.backend != backend::VULKAN {
        return None;
    }
    // SAFETY: for this backend, it points to the host's description, or is null. `size` comes first in all
    // versions of it.
    let size = unsafe { raw.device.cast::<u32>().as_ref() }?;
    if usize::try_from(*size).ok()? < size_of::<VulkanDevice>() {
        return None;
    }
    // SAFETY: it is large enough, checked above. It is never changed or freed.
    let shared = unsafe { raw.device.cast::<VulkanDevice>().as_ref() }?;
    // SAFETY: the host's lists have these lengths, and are never changed or freed.
    let (instance_extensions, device_extensions) = unsafe {
        (
            names(shared.instance_extensions, shared.instance_extension_count)?,
            names(shared.device_extensions, shared.device_extension_count)?,
        )
    };
    // SAFETY: both are the type of `vkGetInstanceProcAddr`. `vk::Instance` is a transparent wrapper of a
    // pointer, and so is the `Option` of a function that it returns.
    let get_instance_proc_addr = unsafe {
        mem::transmute::<GetInstanceProcAddr, vk::PFN_vkGetInstanceProcAddr>(
            shared.get_instance_proc_addr,
        )
    };
    let functions = ash::StaticFn {
        get_instance_proc_addr,
    };
    // SAFETY: the function and the handles come from the host, belong together and are never destroyed.
    let (entry, instance, device) = unsafe {
        let entry = ash::Entry::from_static_fn(functions.clone());
        let instance = ash::Instance::load(&functions, handle(shared.instance)?);
        let device = ash::Device::load(instance.fp_v1_0(), handle(shared.device)?);
        (entry, instance, device)
    };
    // SAFETY: the instance has this version and these extensions, which include all that wgpu would ask for.
    // With the callback, wgpu does not destroy it.
    let instance = unsafe {
        vulkan::Instance::from_raw(
            entry,
            instance,
            shared.instance_version,
            0,
            None,
            instance_extensions,
            wgpu::InstanceFlags::empty(),
            wgpu::MemoryBudgetThresholds::default(),
            false,
            wgpu::VulkanSwapchainKind::Native,
            None,
            Some(Box::new(|| {})),
        )
    };
    let instance = instance.ok()?;
    let adapter = instance.expose_adapter(handle(shared.physical_device)?)?;
    let properties = adapter.adapter.physical_device_capabilities().properties();
    if properties.api_version < vk::API_VERSION_1_3 {
        return None;
    }
    let descriptor = wgpu::DeviceDescriptor {
        label: Some("the shell's device"),
        required_limits: adapter.capabilities.limits.clone(),
        // Each module reserves memory of its own, and the default is at least 128 MB.
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..wgpu::DeviceDescriptor::default()
    };
    // SAFETY: the device belongs to this adapter, and has the queue and the extensions. The features are
    // discussed above. With the callback, wgpu does not destroy it.
    let open = unsafe {
        adapter.adapter.device_from_raw(
            device,
            Some(Box::new(|| {})),
            &device_extensions,
            descriptor.required_features,
            &descriptor.required_limits,
            &descriptor.memory_hints,
            shared.queue_family,
            shared.queue_index,
        )
    };
    let open = open.ok()?;
    // SAFETY: the adapter comes from this instance and the device from this adapter, with the features and
    // limits of the descriptor.
    let opened = unsafe {
        wgpu::Instance::from_hal::<Vulkan>(instance)
            .create_adapter_from_hal(adapter)
            .create_device_from_hal(open, &descriptor)
    };
    let (device, queue) = opened.ok()?;
    Some(Gpu { device, queue })
}

/// Wraps the shell's texture. This is cheap enough to do in every frame.
///
/// # Safety
///
/// `raw` was filled in by the host during the running call, and `device` wraps the device in it. The texture is
/// not wrapped already, since each wrapper keeps track of the layout by itself.
pub(super) unsafe fn texture(device: &wgpu::Device, raw: &RawCanvas) -> Option<wgpu::Texture> {
    if raw.backend != backend::VULKAN {
        return None;
    }
    let image: vk::Image = handle(raw.texture)?;
    let descriptor = super::descriptor(raw);
    // SAFETY: the device is only used to wrap the image, which is as described. With the callback, wgpu does
    // not destroy it.
    let texture = unsafe {
        device.as_hal::<Vulkan>()?.texture_from_raw(
            image,
            &TextureDescriptor {
                label: descriptor.label,
                size: descriptor.size,
                mip_level_count: descriptor.mip_level_count,
                sample_count: descriptor.sample_count,
                dimension: descriptor.dimension,
                format: descriptor.format,
                usage: wgpu::TextureUses::COLOR_TARGET | wgpu::TextureUses::RESOURCE,
                memory_flags: MemoryFlags::empty(),
                texture_binding_view_dimension: None,
                view_formats: Vec::new(),
            },
            Some(Box::new(|| {})),
            vulkan::TextureMemory::External,
        )
    };
    // SAFETY: the texture belongs to this device and is as described. The contract says that it has defined
    // contents and is in the layout of this state.
    Some(unsafe {
        device.create_texture_from_hal::<Vulkan>(
            texture,
            &descriptor,
            wgpu::TextureUses::RESOURCE,
            true,
        )
    })
}

/// Puts the textures into the layout in which the shell expects them. They can't be used after that, since the
/// shell may destroy them. wgpu then reports an error instead.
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

/// The Vulkan handle in a pointer. `None` if it is null.
fn handle<T: Handle>(pointer: *mut c_void) -> Option<T> {
    let handle = u64::try_from(pointer.expose_provenance()).ok()?;
    (handle != 0).then(|| T::from_raw(handle))
}

/// The names in a list of the host. `None` if it is null.
///
/// # Safety
///
/// Unless it is null, `list` points to `count` strings that end with a zero byte. None of it is ever changed or
/// freed.
unsafe fn names(list: *const *const c_char, count: usize) -> Option<Vec<&'static CStr>> {
    if list.is_null() {
        return None;
    }
    (0..count)
        .map(|index| {
            // SAFETY: the list has `count` entries.
            let name = unsafe { *list.add(index) };
            // SAFETY: it is not null, and the caller guarantees the rest.
            (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) })
        })
        .collect()
}
