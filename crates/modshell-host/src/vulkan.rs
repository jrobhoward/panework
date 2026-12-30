//! Shares the shell's Vulkan device with modules.

use std::ffi::{CStr, c_char, c_void};
use std::mem;
use std::ptr;

use ash::vk::{self, Handle};
use egui_wgpu::wgpu;
use modshell_abi::{GetInstanceProcAddr, VulkanDevice};
use wgpu::hal::vulkan::Api as Vulkan;

/// Describes the device for modules. `None` if it does not use Vulkan.
///
/// The device and the description are never freed. Modules may use them until the process exits, and Vulkan
/// has no way for them to keep a device alive themselves.
pub(crate) fn share(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<&'static VulkanDevice> {
    // SAFETY: the device is only looked at here, and not destroyed.
    let shared = unsafe { device.as_hal::<Vulkan>() }?;
    let instance = shared.shared_instance();
    let (instance_extensions, instance_extension_count) = names(instance.extensions());
    let (device_extensions, device_extension_count) = names(shared.enabled_device_extensions());
    // SAFETY: both are the type of `vkGetInstanceProcAddr`. `vk::Instance` is a transparent wrapper of a
    // pointer, and so is the `Option` of a function that it returns.
    let get_instance_proc_addr = unsafe {
        mem::transmute::<vk::PFN_vkGetInstanceProcAddr, GetInstanceProcAddr>(
            instance.entry().static_fn().get_instance_proc_addr,
        )
    };
    let description = VulkanDevice {
        size: SIZE,
        instance_version: instance.instance_api_version(),
        queue_family: shared.queue_family_index(),
        queue_index: shared.queue_index(),
        get_instance_proc_addr,
        instance: pointer(instance.raw_instance().handle())?,
        physical_device: pointer(shared.raw_physical_device())?,
        device: pointer(shared.raw_device().handle())?,
        instance_extensions,
        instance_extension_count,
        device_extensions,
        device_extension_count,
    };
    // These clones keep the device, and the device keeps the instance.
    mem::forget((device.clone(), queue.clone()));
    Some(Box::leak(Box::new(description)))
}

/// The `VkQueue` and the `VkImage`, for a [`Canvas`](modshell_abi::Canvas).
pub(crate) fn handles(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Option<(*mut c_void, *mut c_void)> {
    // SAFETY: both are only looked at here, and not destroyed.
    let (queue, texture) = unsafe {
        (
            queue.as_hal::<Vulkan>()?.as_raw(),
            texture.as_hal::<Vulkan>()?.raw_handle(),
        )
    };
    Some((pointer(queue)?, pointer(texture)?))
}

/// A handle as a pointer. `None` if it does not fit, which can only be so on systems with 32 bits.
fn pointer(handle: impl Handle) -> Option<*mut c_void> {
    let address = usize::try_from(handle.as_raw()).ok()?;
    Some(ptr::with_exposed_provenance_mut(address))
}

/// The list and its length. It is never freed.
fn names(extensions: &[&'static CStr]) -> (*const *const c_char, usize) {
    let names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();
    let names = Vec::leak(names);
    (names.as_ptr(), names.len())
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "it is a small struct with a fixed layout"
)]
const SIZE: u32 = size_of::<VulkanDevice>() as u32;
