#![allow(non_snake_case)]

use proptest::collection::vec;
use proptest::prelude::{Strategy, any, prop, prop_oneof, proptest};
use rstest::rstest;

use super::*;

const OPTIONS: TextureOptions = TextureOptions {
    magnification: TextureFilter::Linear,
    minification: TextureFilter::Linear,
    wrap: TextureWrap::ClampToEdge,
    mipmap: None,
};

fn patch(pos: Option<[u32; 2]>, size: [u32; 2], bytes: usize) -> TexturePatch {
    TexturePatch {
        id: 1,
        pos,
        size,
        options: OPTIONS,
        rgba: vec![0; bytes],
    }
}

/// With texture 1, of 4 by 4 pixels.
fn textures(ctx: &Context) -> Textures {
    let mut textures = Textures::default();
    textures.apply(ctx, &patch(None, [4, 4], 64)).unwrap();
    textures
}

fn triangle() -> Primitive {
    let vertex = Vertex {
        pos: [1.0, 2.0],
        uv: [0.0, 0.0],
        rgba: [1, 2, 3, 4],
    };
    Primitive {
        clip_rect: [0.0, 0.0, 10.0, 10.0],
        texture_id: 1,
        indices: vec![0, 1, 2],
        vertices: vertex.to_le_bytes().repeat(3),
    }
}

#[rstest]
#[case::empty(patch(None, [0, 4], 0))]
#[case::too_large(patch(None, [1_000_000, 1], 4_000_000))]
#[case::overflowing(patch(None, [u32::MAX, u32::MAX], 4))]
#[case::too_few_bytes(patch(None, [2, 2], 15))]
#[case::too_many_bytes(patch(None, [2, 2], 17))]
#[case::outside(patch(Some([3, 0]), [2, 1], 8))]
#[case::far_outside(patch(Some([u32::MAX, 0]), [1, 1], 4))]
#[case::unknown(TexturePatch { id: 9, ..patch(Some([0, 0]), [1, 1], 4) })]
fn apply____bad_patch____is_rejected(#[case] patch: TexturePatch) {
    let ctx = Context::default();
    let mut textures = textures(&ctx);

    assert!(textures.apply(&ctx, &patch).is_err());
}

#[test]
fn apply____patch_up_to_the_edge____is_accepted() {
    let ctx = Context::default();
    let mut textures = textures(&ctx);

    assert_eq!(
        textures.apply(&ctx, &patch(Some([2, 2]), [2, 2], 16)),
        Ok(())
    );
}

#[test]
fn mesh____valid____is_moved_by_offset() {
    let textures = textures(&Context::default());

    let (clip, mesh) = textures
        .mesh(&triangle(), Vec2::new(100.0, 50.0))
        .unwrap()
        .unwrap();

    assert_eq!(clip.min, pos2(100.0, 50.0));
    assert_eq!(mesh.vertices[0].pos, pos2(101.0, 52.0));
    assert!(mesh.is_valid());
}

#[rstest]
#[case::index_range(Primitive { indices: vec![0, 1, 3], ..triangle() })]
#[case::index_count(Primitive { indices: vec![0, 1], ..triangle() })]
#[case::vertex_bytes(Primitive { vertices: vec![0; 61], ..triangle() })]
#[case::unknown_texture(Primitive { texture_id: 9, ..triangle() })]
fn mesh____bad_primitive____is_rejected(#[case] primitive: Primitive) {
    let textures = textures(&Context::default());

    assert!(textures.mesh(&primitive, Vec2::ZERO).is_err());
}

#[test]
fn mesh____canvas____is_found_only_if_it_exists() {
    let mut textures = textures(&Context::default());
    textures.set_canvases([(1, TextureId::User(7))].into());
    let on_canvas = |id: u64| Primitive {
        texture_id: id | CANVAS_BIT,
        ..triangle()
    };

    let (_, mesh) = textures.mesh(&on_canvas(1), Vec2::ZERO).unwrap().unwrap();

    assert_eq!(mesh.texture_id, TextureId::User(7));
    assert!(textures.mesh(&on_canvas(2), Vec2::ZERO).is_err());
}

#[test]
fn mesh____not_a_number____is_skipped() {
    let textures = textures(&Context::default());
    let mut bad_vertex = triangle();
    bad_vertex.vertices[..4].copy_from_slice(&f32::NAN.to_le_bytes());
    let bad_clip = Primitive {
        clip_rect: [0.0, f32::NAN, 1.0, 1.0],
        ..triangle()
    };

    assert_eq!(textures.mesh(&bad_vertex, Vec2::ZERO), Ok(None));
    assert_eq!(textures.mesh(&bad_clip, Vec2::ZERO), Ok(None));
}

#[test]
fn cursor_icon____each_egui_cursor____is_covered_once() {
    let mut icons: Vec<String> = CURSORS
        .iter()
        .map(|(_, icon)| format!("{icon:?}"))
        .collect();
    icons.sort();
    icons.dedup();

    assert_eq!(icons.len(), CursorIcon::ALL.len());
    assert_eq!(cursor_icon(200), CursorIcon::Default);
}

fn any_patch() -> impl Strategy<Value = TexturePatch> {
    let side = || prop_oneof![0..6_u32, any::<u32>()];
    let pos = prop::option::of([side(), side()]);
    (0..3_u64, pos, [side(), side()], 0..150_usize).prop_map(|(id, pos, size, bytes)| {
        TexturePatch {
            id,
            ..patch(pos, size, bytes)
        }
    })
}

fn any_primitive() -> impl Strategy<Value = Primitive> {
    let clip_rect = [any::<f32>(), any::<f32>(), any::<f32>(), any::<f32>()];
    (
        0..3_u64,
        clip_rect,
        vec(0..8_u32, 0..9),
        vec(any::<u8>(), 0..160),
    )
        .prop_map(|(texture_id, clip_rect, indices, vertices)| Primitive {
            clip_rect,
            texture_id,
            indices,
            vertices,
        })
}

proptest! {
    #[test]
    fn module_output____arbitrary____never_panics(
        patches in vec(any_patch(), 0..6),
        primitives in vec(any_primitive(), 0..6),
    ) {
        let ctx = Context::default();
        let mut textures = textures(&ctx);
        for patch in &patches {
            let _ = textures.apply(&ctx, patch);
        }
        for primitive in &primitives {
            if let Ok(Some((_, mesh))) = textures.mesh(primitive, Vec2::ZERO) {
                assert!(mesh.is_valid());
            }
        }
        textures.free(&[0, 1, 2, 3]);
    }
}
