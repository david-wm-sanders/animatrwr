//! The two Standard producers share the contour shader and camera presentation.
use crate::render::test_support::shader::{CONTOURS, ULTRA_CONTOURS, kernel_bindings, validate};

const CAMERA: &str = include_str!("../../../../../bevy_animated_pointclouds/src/shaders/raster/camera.wesl");

#[test]
fn standard_contour_variants_match_the_viewer() {
    for (flags, bindings) in [
        ("RINGS,VIEW_BATCH,HARDWARE", &[0, 1, 2, 3, 4, 5, 6][..]),
        (ULTRA_CONTOURS, &[0, 1, 3, 4, 5, 6, 16, 17][..]),
    ] {
        let module = validate(CONTOURS, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&module, "contours"), bindings, "{flags}");
        // Both hosts supply five words per paint and two per saved sample.
        assert_eq!(array_stride(&module, 3), 20);
        assert_eq!(array_stride(&module, 5), 8);
    }
}

fn array_stride(module: &naga::Module, binding: u32) -> u32 {
    let (_, buffer) = module
        .global_variables
        .iter()
        .find(|(_, var)| {
            var.binding
                .as_ref()
                .is_some_and(|b| b.group == 0 && b.binding == binding)
        })
        .unwrap();
    let naga::TypeInner::Array { stride, .. } = module.types[buffer.ty].inner else {
        panic!("expected storage array at binding {binding}");
    };
    stride
}

#[test]
fn only_fading_surfaces_read_the_opacity_uniform() {
    for (flags, expected) in [(None, &[0, 3][..]), (Some("FADE"), &[0, 3, 4][..])] {
        let module = validate(CAMERA, flags).unwrap();
        assert_eq!(kernel_bindings(&module, "triangle"), []);
        assert_eq!(kernel_bindings(&module, "snapshot"), [0, 1, 2]);
        assert_eq!(kernel_bindings(&module, "surface"), expected);
        assert_eq!(array_stride(&module, 3), 8);
    }
}

// CPU references for independent surface effects and packed coverage.
mod references {
    use super::{array_stride, kernel_bindings, validate};
    use crate::render::test_support::surface::{
        DECODE, DepthOwner, Hit, NEAR, SOLID, compose, shade, sweep,
    };
    use crate::render::test_support::tiling::compact::SOURCE;
    use bevy::prelude::Vec4;

    #[test]
    fn height_and_distance_are_independent() {
        let hit = Hit {
            depth: 0.01,
            rgba: u32::MAX,
            height: 27.5,
            distance: 5.,
        };
        assert_eq!(shade(hit, sweep(0.)), Vec4::ZERO);
        assert_eq!(shade(hit, sweep(2.5)), Vec4::splat(0.5));
        assert_eq!(shade(hit, sweep(5.)), Vec4::ONE);
        assert_eq!(shade(hit, NEAR), Vec4::splat(0.5));
    }

    #[test]
    fn fade_each_surface_before_resolving_coverage() {
        let front = Hit {
            depth: 0.8,
            rgba: u32::from_le_bytes([255, 0, 0, 255]),
            height: 27.5,
            distance: 5.,
        };
        let back = Hit {
            depth: 0.2,
            rgba: u32::from_le_bytes([0, 0, 255, 255]),
            ..front
        };
        let empty = Hit {
            depth: -1.,
            rgba: 0,
            ..front
        };
        let a = [front, front, empty, empty];
        let b = [back; 4];
        // Half opacity over half the samples contributes a quarter red.
        let expected = [Vec4::new(0.25, 0., 0.75, 1.)];
        assert_eq!(compose(&a, &b, [sweep(2.5), SOLID]), expected);
        assert_eq!(compose(&b, &a, [SOLID, sweep(2.5)]), expected);
    }

    #[test]
    fn compact_rank_keeps_zero_depth_and_layer_order() {
        assert_eq!(size_of::<DepthOwner>(), 8);
        assert_eq!(size_of::<Hit>(), 16);
        let rank = |owner| DepthOwner { depth: 0., owner }.rank(3);
        assert_eq!([1, 2, 3, 4, 5, 6].map(rank), [1, 4, 2, 5, 3, 6]);
        assert_eq!(
            DepthOwner {
                depth: -1.,
                owner: 0
            }
            .rank(3),
            0
        );
    }

    #[test]
    fn direct_storage_bindings() {
        for (flag, stride) in [("NARROW", 8), ("WIDE", 16)] {
            let raster = validate(SOURCE, Some(flag)).unwrap();
            assert_eq!(kernel_bindings(&raster, "shade_lists"), [0, 3, 5, 8, 9, 11]);
            let decode = validate(DECODE, Some(flag)).unwrap();
            assert_eq!(array_stride(&raster, 9), stride);
            assert_eq!(array_stride(&decode, 0), stride);
            let bindings = kernel_bindings(&decode, "resolve_surface");
            if flag == "NARROW" {
                assert_eq!(bindings, [0, 1, 2]);
            } else {
                assert_eq!(bindings, [0, 2]);
            }
        }
    }
}
