//! Match each shader variant to the resources bound by its replay.
use crate::render::test_support::{
    scale::{
        atlas::{RasterTiles, Style},
        shaders::*,
    },
    shader::{CONTOURS, kernel_bindings, validate},
    tiling::compact::SOURCE,
};

#[test]
fn bounded_counting_requires_device_support_and_explicit_selection() {
    let waves = wgpu::Features::SUBGROUP;
    assert_eq!(count_rounds(None, waves), 0);
    assert_eq!(count_rounds(Some("direct"), waves), 0);
    for (mode, cap) in [("first", 1), ("2", 2), ("3", 3), ("4", 4)] {
        assert_eq!(count_rounds(Some(mode), wgpu::Features::empty()), 0);
        assert_eq!(count_rounds(Some(mode), waves), cap);
        for style in [Style::Classic, Style::Main] {
            let flags = count_flags(cap, style);
            let module = validate(ATLAS, Some(&flags)).unwrap();
            assert_eq!(kernel_bindings(&module, "bin_grouped_tiles"), [3, 4, 7, 16]);
        }
        let flags = format!("{},CHECK_GROUPS", count_flags(cap, Style::Main));
        let probe = validate(ATLAS, Some(&flags)).unwrap();
        assert_eq!(kernel_bindings(&probe, "check_grouped_writes"), [4]);
    }
}

#[test]
fn two_round_scatter_uses_the_direct_list_bindings() {
    assert_eq!(count_rounds(Some("2+scatter"), wgpu::Features::empty()), 0);
    assert_eq!(count_rounds(Some("2+scatter"), wgpu::Features::SUBGROUP), 2);
    for style in [Style::Classic, Style::Main] {
        let flags = format!("{},GROUPED_SCATTER", count_flags(2, style));
        let module = validate(ATLAS, Some(&flags)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "bin_grouped_tiles"),
            [3, 4, 5, 7, 8, 16]
        );
    }
}

#[test]
#[should_panic(expected = "unknown RWR_WAVE_COUNT")]
fn reject_unqualified_grouping_cap() {
    count_rounds(Some("5"), wgpu::Features::SUBGROUP);
}

#[test]
fn tiled_shader_bindings() {
    for flags in ["WAVE_AUDIT", "MAIN_ONLY,WAVE_AUDIT"] {
        let traced = validate(ATLAS, Some(flags)).unwrap();
        for entry in ["count_actor_tiles", "fill_actor_tiles"] {
            assert_eq!(kernel_bindings(&traced, entry), [3, 4, 5, 7, 8, 16, 18]);
        }
    }
    let module = validate(ATLAS, None).unwrap();
    for entry in ["count_actor_tiles", "fill_actor_tiles"] {
        assert_eq!(kernel_bindings(&module, entry), [3, 4, 5, 7, 8, 16]);
    }
    for entry in ["shade_actor_tiles", "shade_actor_pixels"] {
        assert_eq!(kernel_bindings(&module, entry), [0, 3, 5, 8, 9, 11, 16, 17]);
    }
}

#[test]
fn candidate_shaders_share_bindings_and_budget() {
    for (feature, entry, expected) in [
        (None, "shade_candidates", 2048),
        (Some("PACKED"), "shade_candidates", 2048),
        (Some("PACKED,DEPTH_REJECT"), "shade_candidates", 2064),
        (Some("PACKED,FOUR_PX"), "shade_quadrant", 512),
        (Some("PACKED,LOCAL_TILE"), "shade_local", 2048),
        (Some("PACKED,LOCAL_TILE,REUSE"), "shade_local", 512),
        (Some("PACKED,FOUR_PX,SHORT_GROUP"), "shade_quadrant", 512),
    ] {
        let module = validate(DISTRIBUTE, feature).unwrap();
        assert_eq!(kernel_bindings(&module, entry), [0, 3, 5, 8, 9, 11, 16, 17]);
        let mut layout = naga::proc::Layouter::default();
        layout.update(module.to_ctx()).unwrap();
        let bytes: u32 = module
            .global_variables
            .iter()
            .filter(|(_, v)| v.space == naga::AddressSpace::WorkGroup)
            .map(|(_, v)| layout[v.ty].size)
            .sum();
        assert_eq!(bytes, expected);
    }
}

#[test]
fn local_offsets_bind_block_bases_in_each_consumer() {
    for (entry, flags) in [
        ("fill_actor_tiles", DIRECT),
        ("bin_grouped_tiles", GROUP),
        ("bin_grouped_tiles", &format!("{GROUP},LEADER_BASE")),
    ] {
        let module = validate(ATLAS, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&module, entry), [3, 4, 5, 6, 7, 8, 16]);
    }
    let absolute = validate(DISTRIBUTE, Some(EMPTY_ABS)).unwrap();
    assert_eq!(
        kernel_bindings(&absolute, "shade_candidates"),
        [0, 3, 5, 8, 9, 11, 16, 17]
    );
    for flags in [PACK, EMPTY_REL, "PACKED,LOCAL_OFFSETS,BROADCAST_BASE"] {
        let module = validate(DISTRIBUTE, Some(flags)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "shade_candidates"),
            [0, 3, 5, 6, 8, 9, 11, 16, 17]
        );
    }
}

#[test]
fn local_quadrants_keep_parent_bins_and_bindings() {
    for shape in [
        RasterTiles::Reject,
        RasterTiles::AuditReject,
        RasterTiles::Local,
        RasterTiles::Reuse,
        RasterTiles::ByWidth,
        RasterTiles::ByLength,
    ] {
        assert_eq!(shape.bins(), RasterTiles::Eight);
        let module = validate(DISTRIBUTE, Some(&shape.flags(PACK))).unwrap();
        let mut bindings = vec![0, 3, 5, 6, 8, 9, 11, 16, 17];
        if matches!(shape, RasterTiles::ByWidth | RasterTiles::AuditReject) {
            bindings.push(18);
        }
        assert_eq!(kernel_bindings(&module, shape.entry()), bindings);
        let entry = module
            .entry_points
            .iter()
            .find(|p| p.name == shape.entry())
            .unwrap();
        assert_eq!(entry.workgroup_size, [8, 8, 1]);
    }
}

#[test]
fn quadrant_shader_keeps_bindings_and_shrinks_winners() {
    for shape in [RasterTiles::Four, RasterTiles::FourShort] {
        let module = validate(DISTRIBUTE, Some(&shape.flags(PACK))).unwrap();
        assert_eq!(
            kernel_bindings(&module, "shade_quadrant"),
            [0, 3, 5, 6, 8, 9, 11, 16, 17]
        );
        let entry = module
            .entry_points
            .iter()
            .find(|p| p.name == "shade_quadrant")
            .unwrap();
        let width = if shape == RasterTiles::FourShort {
            32
        } else {
            64
        };
        assert_eq!(entry.workgroup_size, [width, 1, 1]);
        for (name, flags) in [("fill_actor_tiles", DIRECT), ("bin_grouped_tiles", GROUP)] {
            let scatter = validate(ATLAS, Some(&shape.flags(flags))).unwrap();
            assert_eq!(kernel_bindings(&scatter, name), [3, 4, 5, 6, 7, 8, 16]);
        }
    }
}

#[test]
fn wave_scan_bindings_match_the_portable_passes() {
    let module = validate(SOURCE, Some("WAVE_SCAN")).unwrap();
    assert_eq!(kernel_bindings(&module, "wave_scan"), [4, 5, 6, 7]);
    assert_eq!(kernel_bindings(&module, "wave_totals"), [6, 7, 8]);
}

#[test]
fn screen_resolve_bindings() {
    let module = validate(RESOLVE, None).unwrap();
    assert_eq!(
        kernel_bindings(&module, "resolve_screen"),
        [0, 1, 2, 3, 4, 5, 6]
    );
}

#[test]
fn contour_bindings() {
    for feature in [None, Some("GLOW"), Some("RINGS")] {
        let module = validate(CONTOURS, feature).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 16, 17]
        );
    }
    for feature in ["REJECT_EMPTY", "GLOW,REJECT_EMPTY", "REJECT_EMPTY,RINGS"] {
        let module = validate(CONTOURS, Some(feature)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 6, 16, 17]
        );
    }
    for flags in ["BUILD_LIST", "BUILD_LIST,WAVE_LIST"] {
        let module = validate(CONTOURS, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&module, "list_blocks"), [6, 7, 8, 16]);
    }
    for feature in ["COMPACT", "GLOW,COMPACT", "COMPACT,RINGS"] {
        let module = validate(CONTOURS, Some(feature)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "contours"),
            [0, 1, 2, 3, 4, 5, 7, 16, 17]
        );
    }
    let module = validate(RESOLVE, Some("FILTERED")).unwrap();
    assert_eq!(kernel_bindings(&module, "resolve_screen"), [0, 3, 4, 5, 6]);
}

#[test]
fn diagnostic_bindings_match_each_store_path() {
    for name in STORE_FEATURES {
        for reject in [false, true] {
            let flags = if reject {
                format!("{name},REJECT_EMPTY")
            } else {
                name.to_owned()
            };
            let module = validate(CONTOURS, Some(&flags)).unwrap();
            let mut expected = vec![0, 3, 4, 5, 16];
            if name != "RAW_STORE" {
                expected.extend([1, 2]);
            }
            if reject {
                expected.push(6);
            }
            expected.sort_unstable();
            assert_eq!(kernel_bindings(&module, "contours"), expected);
        }
    }
}
