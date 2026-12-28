//! Conservative culling must preserve visible samples, even in partial edge cells.
use crate::{
    bounds::BoneBounds,
    render::test_support::{
        culling::{
            Camera, Character, DEPTH, Masks, PAGED, VISIBILITY, View,
            coverage::{Coverage, SUB},
            hidden, query,
        },
        raster::Instance,
        shader::{kernel_bindings, trial::EFFECTS, validate},
        tiling::compact::SOURCE,
    },
};
use bevy::{camera::primitives::Aabb, prelude::*};
use bevy_rwr_assets::{VoxelPoint, VoxelPosition};

#[test]
fn shared_union_keeps_view_holes_and_uncullable_slots() {
    let mut actors: Vec<_> = (0..34)
        .map(|_| Character {
            world: GlobalTransform::from_translation(Vec3::X * 100.),
            bounds: Some(Aabb::from_min_max(-Vec3::ONE, Vec3::ONE)),
        })
        .collect();
    actors[0].bounds = None;
    actors[31].world = GlobalTransform::IDENTITY;
    actors[32].world = GlobalTransform::IDENTITY;
    let views = [[0, 31, 33], [31, 32, 33]].map(|slots| {
        View::new(
            Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * 12.),
            (0..34).map(|i| slots.contains(&i)).collect(),
        )
    });
    let mask = Masks::build(&views, &actors, true);
    assert_eq!(mask.bits, [0x8000_0001, 1, 0x8000_0001, 0, 0x8000_0000, 1]);
}

#[test]
fn uncertain_queries_never_prove_occlusion() {
    let p = [VoxelPoint {
        position: VoxelPosition::new(0, 0, 0).unwrap(),
        bone_index: 0,
        color: LinearRgba::RED,
    }];
    let camera = Camera::new(UVec2::new(129, 131), Vec3::ZERO, Vec3::Z * 12.);
    let mut actor = Character::posed(&Instance::new(0..1), &BoneBounds::new(&p));
    let [left, top, right, bottom, z] = query(&actor, &camera);
    assert!(left < 64 && right > 64 && top < 65 && bottom > 65 && z > 0);
    actor.world = GlobalTransform::from_translation(Vec3::Z * 11.89);
    assert_eq!(query(&actor, &camera), [0; 5]);
    actor.bounds = None;
    assert_eq!(query(&actor, &camera), [0; 5]);
}

#[test]
fn retain_holes_and_equal_depth_at_partial_cell_boundaries() {
    let size = UVec2::new(131, 67);
    let mut depth = vec![[123; 4]; 131 * 67];
    let mut q = [13, 7, 130, 65, 122, 0];
    for coarse in [true, false] {
        assert!(hidden(q, size, &depth, coarse));
        depth[131 * 66 + 130][3] = 0;
        assert!(!hidden(q, size, &depth, coarse));
        depth[131 * 66 + 130][3] = 123;
    }
    q[4] = 123;
    assert!(!hidden(q, size, &depth, true));
    assert!(!hidden([0; 6], size, &depth, false));
}

#[test]
fn one_clear_sample_prevents_rejection_only_in_the_touched_cells() {
    let size = UVec2::new(96, 32);
    let mut depth = vec![[123; 4]; 96 * 32];
    let q = [8, 0, 80, 8, 122, 0];
    // Column 7 belongs to the coarse cell but lies outside the fine cells.
    depth[7][0] = 0;
    assert!(!hidden(q, size, &depth, true));
    assert!(hidden(q, size, &depth, false));
    depth[7][0] = 123;
    for lane in 0..4 {
        depth[8][lane] = 0;
        assert!(!hidden(q, size, &depth, true));
        assert!(!hidden(q, size, &depth, false));
        depth[8][lane] = 123;
    }
}

#[test]
fn sample_masks_distinguish_self_and_actor_overlap() {
    let mut c = Coverage::new(UVec2::new(65, 1));
    let rect = bevy::math::URect::new(63, 0, 65, 1);
    let lo = UVec2::new(63 * SUB + 128, 0);
    let hi = UVec2::new(64 * SUB + 128, SUB);
    c.square(lo, hi);
    c.square(lo, hi);
    c.finish_actor(rect);
    assert_eq!(c.totals(), [4, 0]);
    c.square(lo, hi);
    c.finish_actor(rect);
    assert_eq!(c.totals(), [4, 4]);
}

#[test]
fn projection_reads_only_its_own_view_mask() {
    let module = validate(SOURCE, Some("CULL")).unwrap();
    assert_eq!(kernel_bindings(&module, "project"), [0, 1, 2, 3, 15]);
    assert_eq!(
        kernel_bindings(&validate(VISIBILITY, None).unwrap(), "visibility"),
        [0, 1, 2, 3]
    );
}

#[test]
fn depth_variants_bind_only_the_levels_they_read() {
    for (variant, select, covered) in [
        (None, vec![0, 2, 4, 5], vec![6, 7]),
        (
            Some("HIERARCHY,DEPTH"),
            vec![0, 2, 3, 4, 5],
            vec![0, 1, 6, 7],
        ),
    ] {
        let m = validate(DEPTH, variant).unwrap();
        assert_eq!(kernel_bindings(&m, "reduce8"), [0, 1, 2]);
        assert_eq!(kernel_bindings(&m, "reduce32"), [0, 2, 3]);
        assert_eq!(kernel_bindings(&m, "select_draws"), select);
        assert_eq!(kernel_bindings(&m, "covered"), covered);
    }
}

#[test]
fn depth_filter_uses_packed_surface_inputs() {
    let module = validate(EFFECTS, Some("SCENE_DEPTH")).unwrap();
    assert_eq!(kernel_bindings(&module, "pack_surface"), [0, 5, 16, 17]);
}

#[test]
fn tiled_pair_bindings() {
    let module = validate(PAGED, None).unwrap();
    assert_eq!(
        kernel_bindings(&module, "gather_tiles"),
        [2, 8, 9, 18, 19, 20, 21, 22, 23]
    );
}
