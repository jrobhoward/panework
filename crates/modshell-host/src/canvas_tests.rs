#![allow(non_snake_case)]

use super::*;

const SIZE: [u32; 2] = [20, 10];

#[test]
fn get____no_renderer____is_unavailable() {
    let canvases = Canvases::default();

    let result = canvases.get(0, "a", 1, SIZE);

    assert_eq!(result.unwrap_err(), status::UNAVAILABLE);
}

/// These need a GPU. Canvases don't work on other systems yet.
#[cfg(target_os = "macos")]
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
