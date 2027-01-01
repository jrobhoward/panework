#![allow(non_snake_case)]

use super::*;

const SIZE: [u32; 2] = [20, 10];

#[test]
fn get____no_renderer____is_unavailable() {
    let canvases = Canvases::default();

    let result = canvases.get(0, "a", 1, SIZE);

    assert_eq!(result.unwrap_err(), status::UNAVAILABLE);
}

/// These need a GPU.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod with_gpu {
    use modshell_testing::gpu;
    use rstest::rstest;

    use super::*;

    fn canvases() -> (Canvases, RenderState) {
        let state = gpu();
        let canvases = Canvases::default();
        canvases.set_renderer(&state);
        (canvases, state)
    }

    #[test]
    fn get____same_size____is_the_same_texture() {
        let (canvases, _) = canvases();
        let first = canvases.get(0, "a", 1, SIZE).unwrap();
        let shown = canvases.finish(0, "a", false);

        let second = canvases.get(0, "a", 1, SIZE).unwrap();

        assert_eq!([first.width, first.height], SIZE);
        assert_eq!(first.texture, second.texture);
        assert_eq!(canvases.finish(0, "a", false), shown);
    }

    #[test]
    fn get____other_size_or_panel____is_another_texture() {
        let (canvases, _) = canvases();
        let first = canvases.get(0, "a", 1, SIZE).unwrap();

        let larger = canvases.get(0, "a", 1, [30, 10]).unwrap();
        let elsewhere = canvases.get(0, "b", 1, SIZE).unwrap();
        let other_module = canvases.get(1, "a", 1, SIZE).unwrap();

        assert_eq!([larger.width, larger.height], [30, 10]);
        assert_ne!(first.texture, elsewhere.texture);
        assert_ne!(elsewhere.texture, other_module.texture);
    }

    #[test]
    fn get____other_size_in_the_same_frame____keeps_the_first_texture_until_the_module_returns() {
        let (canvases, state) = canvases();
        canvases.get(0, "a", 1, SIZE).unwrap();

        canvases.get(0, "a", 1, [30, 10]).unwrap();

        let old = canvases.replaced.borrow()[0].clone();
        assert_eq!([old.width(), old.height()], SIZE);
        canvases.finish(0, "a", false);
        assert!(canvases.replaced.borrow().is_empty());
        // Runs what waits for the GPU.
        let polled = state.device.poll(wgpu::PollType::wait_indefinitely());
        assert!(polled.unwrap().wait_finished());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn get____vulkan____describes_the_shells_device() {
        use modshell_abi::{VulkanDevice, backend};

        let (canvases, _) = canvases();

        let canvas = canvases.get(0, "a", 1, SIZE).unwrap();

        assert_eq!(canvas.backend, backend::VULKAN);
        assert!(!canvas.queue.is_null() && !canvas.texture.is_null());
        // SAFETY: for this backend, it is a description that is never freed.
        let device = unsafe { &*canvas.device.cast::<VulkanDevice>() };
        assert_eq!(device.size as usize, size_of::<VulkanDevice>());
        assert!(!device.instance.is_null() && !device.device.is_null());
        assert!(device.instance_extension_count > 0 && device.device_extension_count > 0);
        // SAFETY: the function and the instance are the shell's, and the name ends with a zero byte.
        let function = unsafe {
            (device.get_instance_proc_addr)(device.instance, c"vkGetDeviceProcAddr".as_ptr())
        };
        assert!(function.is_some());
    }

    #[cfg(windows)]
    #[test]
    fn get____direct3d____has_the_shells_handles() {
        use modshell_abi::backend;

        let (canvases, _) = canvases();

        let canvas = canvases.get(0, "a", 1, SIZE).unwrap();

        assert_eq!(canvas.backend, backend::DX12);
        assert_eq!(canvas.size as usize, size_of::<Canvas>());
        assert!(!canvas.device.is_null() && !canvas.queue.is_null() && !canvas.texture.is_null());
    }

    #[rstest]
    #[case::no_width(1, [0, 10])]
    #[case::too_high(1, [10, u32::MAX])]
    #[case::reserved_bit(CANVAS_BIT, SIZE)]
    fn get____impossible____is_refused(#[case] id: u64, #[case] size: [u32; 2]) {
        let (canvases, _) = canvases();

        assert_eq!(
            canvases.get(0, "a", id, size).unwrap_err(),
            status::INTERNAL
        );
    }

    #[test]
    fn get____too_many____is_refused() {
        let (canvases, _) = canvases();
        for id in 0..MAX_CANVASES as u64 {
            canvases.get(0, "a", id, SIZE).unwrap();
        }

        assert!(canvases.get(0, "a", 99, SIZE).is_err());
        assert!(canvases.get(0, "a", 0, SIZE).is_ok());
    }

    #[test]
    fn close____one_of_two_panels____drops_only_its_canvases() {
        let (canvases, state) = canvases();
        let shown = ["a#1", "a#2"].map(|panel_id| {
            canvases.get(0, panel_id, 1, SIZE).unwrap();
            canvases.finish(0, panel_id, false)[&1]
        });

        canvases.close(0, "a#1");

        let is_known = shown.map(|id| state.renderer.read().texture(&id).is_some());
        assert_eq!(is_known, [false, true]);
        assert_eq!(canvases.panels.borrow().len(), 1);
    }

    #[test]
    fn finish____not_asked_for_or_failed____is_dropped() {
        let (canvases, state) = canvases();
        for id in [1, 2] {
            canvases.get(0, "a", id, SIZE).unwrap();
        }
        let both = canvases.finish(0, "a", false);
        let is_known = |id: u64| state.renderer.read().texture(&both[&id]).is_some();

        canvases.get(0, "a", 2, SIZE).unwrap();
        let shown = canvases.finish(0, "a", false);
        assert!(shown.contains_key(&2) && shown.len() == 1);
        assert!(!is_known(1) && is_known(2));

        canvases.get(0, "a", 2, SIZE).unwrap();
        assert!(canvases.finish(0, "a", true).is_empty());
        assert!(!is_known(2));
    }
}
