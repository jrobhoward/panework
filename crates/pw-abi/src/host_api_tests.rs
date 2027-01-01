#![allow(non_snake_case)]

use rstest::rstest;

use super::*;

unsafe extern "C" fn call_service(
    _ctx: *mut c_void,
    _request: *const u8,
    _len: usize,
    _sink: Sink,
    _sink_ctx: *mut c_void,
) -> i32 {
    status::NOT_FOUND
}

unsafe extern "C" fn run_command(_ctx: *mut c_void, _id: *const u8, len: usize) -> i32 {
    i32::try_from(len).unwrap()
}

unsafe extern "C" fn request_repaint(_ctx: *mut c_void) {}

unsafe extern "C" fn service_changed(_ctx: *mut c_void, _service: *const u8, _len: usize) -> i32 {
    status::OK
}

unsafe extern "C" fn set_selection(_ctx: *mut c_void, _selection: *const u8, _len: usize) -> i32 {
    status::OK
}

unsafe extern "C" fn accept_drop(_ctx: *mut c_void) -> i32 {
    status::OK
}

unsafe extern "C" fn canvas(
    _ctx: *mut c_void,
    _id: u64,
    _width: u32,
    _height: u32,
    _canvas: *mut Canvas,
) -> i32 {
    status::UNAVAILABLE
}

unsafe extern "C" fn request_service(
    _ctx: *mut c_void,
    _request: *const u8,
    _len: usize,
    _id: *mut u64,
) -> i32 {
    status::OK
}

fn table() -> HostApi {
    HostApi {
        size: HostApi::SIZE,
        abi: ABI_VERSION,
        ctx: ptr::null_mut(),
        call_service,
        run_command,
        request_repaint,
        service_changed,
        set_selection,
        start_drag: set_selection,
        accept_drop,
        canvas,
        open_panel: call_service,
        show_panel: set_selection,
        set_panel: set_selection,
        request_service,
        answer: set_selection,
    }
}

#[test]
fn from_bytes____table_at_any_alignment____functions_can_be_called() {
    for offset in 0..align_of::<HostApi>() {
        let mut buffer = vec![0; offset];
        buffer.extend_from_slice(table().as_bytes());

        // SAFETY: the bytes come from a valid table.
        let read = unsafe { HostApi::from_bytes(&buffer[offset..]) }.unwrap();
        // SAFETY: the test function reads neither pointer.
        let code = unsafe { (read.run_command)(read.ctx, ptr::null(), 7) };

        assert_eq!(code, 7);
    }
}

#[test]
fn from_bytes____larger_table_from_newer_host____is_accepted() {
    let mut newer = table();
    newer.size += 8;
    let mut bytes = newer.as_bytes().to_vec();
    bytes.extend_from_slice(&[0xff; 8]);

    // SAFETY: the bytes start with a valid table.
    let read = unsafe { HostApi::from_bytes(&bytes) }.unwrap();

    assert_eq!(read.size, HostApi::SIZE + 8);
}

#[test]
fn from_bytes____cut_short_anywhere____is_rejected() {
    let table = table();
    let bytes = table.as_bytes();

    for len in 0..bytes.len() {
        // SAFETY: refused before any function pointer is read.
        let result = unsafe { HostApi::from_bytes(&bytes[..len]) };

        assert_eq!(
            result.unwrap_err(),
            AbiError::HostApiSize {
                expected: bytes.len(),
                actual: len
            }
        );
    }
}

#[test]
fn from_bytes____size_field_too_small____is_rejected() {
    let mut older = table();
    older.size -= 1;

    // SAFETY: refused before any function pointer is read.
    let result = unsafe { HostApi::from_bytes(older.as_bytes()) };

    assert!(matches!(result, Err(AbiError::HostApiSize { .. })));
}

#[rstest]
#[case(0)]
#[case(ABI_VERSION + 1)]
fn from_bytes____other_abi_version____is_rejected(#[case] abi: u32) {
    let mut other = table();
    other.abi = abi;

    // SAFETY: refused before any function pointer is read.
    let result = unsafe { HostApi::from_bytes(other.as_bytes()) };

    assert_eq!(
        result.unwrap_err(),
        AbiError::AbiVersion {
            expected: ABI_VERSION,
            actual: abi
        }
    );
}

/// Modules that are built already read the fields at these places.
#[cfg(target_pointer_width = "64")]
#[test]
fn vulkan_device____fields____stay_where_they_are() {
    use std::mem::offset_of;

    let places = [
        offset_of!(VulkanDevice, size),
        offset_of!(VulkanDevice, instance_version),
        offset_of!(VulkanDevice, queue_family),
        offset_of!(VulkanDevice, queue_index),
        offset_of!(VulkanDevice, get_instance_proc_addr),
        offset_of!(VulkanDevice, instance),
        offset_of!(VulkanDevice, physical_device),
        offset_of!(VulkanDevice, device),
        offset_of!(VulkanDevice, instance_extensions),
        offset_of!(VulkanDevice, instance_extension_count),
        offset_of!(VulkanDevice, device_extensions),
        offset_of!(VulkanDevice, device_extension_count),
    ];

    assert_eq!(places, [0, 4, 8, 12, 16, 24, 32, 40, 48, 56, 64, 72]);
}
