//! Bounded inputs shared by sparse parity and timing controls.
//! A missing label must never start a multi-view run or a 4K workload.
use super::output::OutputLayout;
use bevy::{prelude::*, render::render_resource::WgpuLimits};

pub const SAMPLES: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    Single,
    Full,
    Partial,
}

#[derive(Debug, PartialEq)]
pub enum Subject {
    Standard(Scene),
    Overlap,
}

// One size and tile width per process. Never fall through to the historical
// 1080p/4K matrix when a case is missing or misspelled.
pub fn parity_case(label: &str) -> Option<(Subject, UVec2, u32)> {
    let [name, width, height, tile] = label.split(',').collect::<Vec<_>>().try_into().ok()?;
    let (subject, side) = if (name, tile) == ("overlap", "8") {
        (Subject::Overlap, 8)
    } else {
        let (scene, side) = scene_storage(name, tile)?;
        (Subject::Standard(scene), side?)
    };
    Some((subject, bounded_size(width, height)?, side))
}

#[test]
fn parity_requires_one_bounded_view() {
    assert_eq!(
        parity_case("overlap,513,387,8"),
        Some((Subject::Overlap, UVec2::new(513, 387), 8))
    );
    assert!(parity_case("full,512,512,4").is_some());
    for case in [
        "",
        "all,512,512,8",
        "single,256,256,4",
        "full,3840,2160,8",
        "single,256,256,8,3,8",
        "full,0,512,8",
    ] {
        assert_eq!(parity_case(case), None);
    }
}

fn bounded_size(width: &str, height: &str) -> Option<UVec2> {
    let size = UVec2::new(width.parse().ok()?, height.parse().ok()?);
    ((1..=1920).contains(&size.x) && (1..=1080).contains(&size.y)).then_some(size)
}

pub fn scene_storage(name: &str, storage: &str) -> Option<(Scene, Option<u32>)> {
    let scene = match name {
        "single" => Scene::Single,
        "partial" => Scene::Partial,
        "full" => Scene::Full,
        _ => return None,
    };
    let tile = match storage {
        "dense" => None,
        "8" => Some(8),
        "4" if scene == Scene::Full => Some(4),
        _ => return None,
    };
    Some((scene, tile))
}

// Each process owns exactly one case. Never default to a series or 4K.
#[derive(Debug, PartialEq)]
pub struct Case {
    pub scene: Scene,
    pub size: UVec2,
    pub tile: Option<u32>,
    pub warmup: u32,
    pub samples: usize,
}

impl Case {
    pub fn parse(label: &str) -> Option<Self> {
        let [scene, width, height, storage, warmup, samples] =
            label.split(',').collect::<Vec<_>>().try_into().ok()?;
        let (scene, tile) = scene_storage(scene, storage)?;
        let size = bounded_size(width, height)?;
        let warmup = warmup.parse().ok()?;
        let samples = samples.parse().ok()?;
        if !(1..=60).contains(&warmup) || !(1..=SAMPLES).contains(&samples) {
            return None;
        }
        Some(Self {
            scene,
            size,
            tile,
            warmup,
            samples,
        })
    }
}

#[test]
fn one_explicit_surface_case() {
    assert_eq!(
        Case::parse("single,256,256,dense,3,8"),
        Some(Case {
            scene: Scene::Single,
            size: UVec2::splat(256),
            tile: None,
            warmup: 3,
            samples: 8,
        })
    );
    assert_eq!(
        Case::parse("full,1920,1080,4,60,120").unwrap().tile,
        Some(4)
    );
    assert_eq!(Case::parse("partial,512,512,8,1,1").unwrap().tile, Some(8));
}

#[test]
fn reject_unbounded_or_invalid_cases() {
    for label in [
        "",
        "single,256,256,dense",
        "all,256,256,dense,3,8",
        "single,256,256,4,3,8",
        "single,256,256,dense,3,8,full",
        "single,0,256,dense,3,8",
        "full,3840,2160,dense,3,8",
        "full,3840,2160,8,3,8",
        "single,256,256,dense,0,8",
        "single,256,256,dense,3,0",
        "single,256,256,dense,61,8",
        "single,256,256,dense,3,121",
    ] {
        assert!(Case::parse(label).is_none(), "{label}");
    }
}

// Preserve the explicit hardware labels from the first comparison.
// The normal sparse modes now use the same direct indexed draw.
pub fn winner_mode(mode: &str) -> (&str, bool) {
    match mode {
        "hardware-region" => ("region", false),
        "hardware-masked" => ("masked", false),
        "compacted-region" => ("region", true),
        "compacted-masked" => ("masked", true),
        _ => (mode, false),
    }
}

#[test]
fn surface_visibility_is_opt_in_for_both_dispatches() {
    for mode in ["region", "masked"] {
        assert_eq!(winner_mode(mode), (mode, false));
        assert_eq!(winner_mode(&format!("hardware-{mode}")), (mode, false));
        assert_eq!(winner_mode(&format!("compacted-{mode}")), (mode, true));
    }
}

// Fixed captures retain their own ceiling regardless of the moving view's budget.
pub const FIXED_LIMIT: u64 = 512 * 1024 * 1024;
pub const SIZE_4K: UVec2 = UVec2::new(3840, 2160);

pub fn uhd_allowed(scene: &str, mode: &str, pilot: bool) -> bool {
    let selected = match scene {
        "far" | "single" | "close" => "region",
        "partial" | "full" => "masked",
        _ => return false,
    };
    if pilot {
        return scene == "full" && mode == selected;
    }
    mode == selected || matches!(mode, "medium" | "high" | "full" | "scissor" | "split")
}

// Check before replacing the camera target. Size the dispatch for every
// candidate tile even if most of them turn out to be empty.
pub fn uhd_fits(limits: &WgpuLimits, listed: bool) -> bool {
    let size = SIZE_4K;
    let groups = if listed {
        size.x.div_ceil(16) * size.y.div_ceil(16)
    } else {
        size.x.div_ceil(8)
    };
    limits.max_texture_dimension_2d >= size.x
        && limits.max_compute_workgroups_per_dimension >= groups
        && limits.max_compute_workgroup_size_x >= 8
        && limits.max_compute_workgroup_size_y >= 8
        && limits.max_compute_workgroup_size_z >= 4
        && limits.max_compute_invocations_per_workgroup >= 256
        && OutputLayout::Packed.bytes(size, limits).is_some()
}

#[test]
fn restrict_uhd_to_selected_paths_and_check_exact_limits() {
    assert!(uhd_allowed("full", "masked", true));
    assert!(!uhd_allowed("partial", "masked", true));
    assert!(!uhd_allowed("full", "region", false));
    assert!(!uhd_allowed("single", "masked", false));
    assert!(uhd_allowed("close", "region", false));
    assert!(uhd_allowed("partial", "masked", false));
    let mut limits = WgpuLimits {
        max_texture_dimension_2d: 3840,
        max_compute_workgroups_per_dimension: 32_400,
        max_storage_buffer_binding_size: 265_420_800,
        max_buffer_size: 265_420_800,
        ..default()
    };
    assert!(uhd_fits(&limits, true));
    limits.max_compute_workgroups_per_dimension -= 1;
    assert!(!uhd_fits(&limits, true));
    assert!(uhd_fits(&limits, false));
    limits.max_storage_buffer_binding_size -= 1;
    assert!(!uhd_fits(&limits, false));
}
