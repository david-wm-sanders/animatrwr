//! CPU rules for the supervised surface comparison workloads.
//! Keep accepted inputs, physical sizes and pool limits identical across runners.
use super::{
    BudgetPolicy, FIXED_POOL_BYTES, Scan, WinnerFormat,
    cases::{SIZE_4K, Scene},
    grow,
};
use crate::render::test_support::admission::{MIXED_TOTAL_MIB, MIXED_WINNER_MIB};
use bevy::prelude::UVec2;

pub const MIB: u64 = 1 << 20;
// Checkpoint D: use compact storage in new offscreen trials. Keep the
// shaded path explicit in controls and matched comparison schedules.
pub const PREFERRED: WinnerFormat = WinnerFormat::DepthOwner;
pub const SIDE: u32 = 8;
pub const SCAN: Scan = Scan::Tile16;
pub const HD: UVec2 = UVec2::new(1920, 1080);
pub(super) const QHD: UVec2 = UVec2::new(2560, 1440);
pub const SMALL: UVec2 = UVec2::new(513, 387);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Workload {
    Grid,
    Single,
    Full,
    Layers,
    Stack,
}

pub fn budget_case(label: &str) -> Option<(Workload, UVec2)> {
    let (subject, size) = label.strip_prefix("budget,")?.split_once(',')?;
    workload(subject, size).filter(|(w, _)| !matches!(w, Workload::Single | Workload::Full))
}

pub fn workload(subject: &str, size: &str) -> Option<(Workload, UVec2)> {
    let size = match size {
        "small" => SMALL,
        "1080" => HD,
        "1440" => QHD,
        "4k" => SIZE_4K,
        _ => return None,
    };
    let scene = match subject {
        "grid" => Workload::Grid,
        "single" => Workload::Single,
        "full" => Workload::Full,
        "layers" => Workload::Layers,
        "stack" if size == SMALL => Workload::Stack,
        _ => return None,
    };
    Some((scene, size))
}

#[derive(Clone, Copy)]
pub struct Variant {
    pub name: &'static str,
    pub policy: BudgetPolicy,
    pub winners: u64,
    pub total: u64,
}

// Checkpoint C selected this single-view budget for 7C. Keep the original
// case labels and run order so the 6D measurements remain comparable.
pub const APPROVED: Variant = Variant {
    name: "middle",
    policy: BudgetPolicy::ResolutionAware,
    winners: MIXED_WINNER_MIB,
    total: MIXED_TOTAL_MIB,
};

#[test]
fn constrain_supervised_budget_cases() {
    assert_eq!(
        budget_case("budget,grid,1440"),
        Some((Workload::Grid, UVec2::new(2560, 1440)))
    );
    assert!(budget_case("budget,stack,4k").is_none());
    assert!(budget_case("budget,layers,8k").is_none());
    assert!(budget_case("budget,grid,1080,4k").is_none());
}

pub fn tile_capacity(bytes: u64, format: WinnerFormat) -> u32 {
    let stride = u64::from(SIDE * SIDE) * 4 * format.stride();
    assert!(bytes > 0 && bytes.is_multiple_of(stride));
    u32::try_from(bytes / stride).unwrap()
}

#[test]
fn two_hd_layers_share_capacity_without_spare_tiles() {
    let shaded = tile_capacity(265_420_800, WinnerFormat::Shaded);
    let compact = tile_capacity(145_981_440, WinnerFormat::DepthOwner);
    assert_eq!(shaded, 64_800);
    assert_eq!(compact, grow(shaded));
    assert_eq!(shaded.min(compact), 2 * (1920 / SIDE) * (1080 / SIDE));
}

pub fn order_options(label: &str) -> Option<(UVec2, bool, bool)> {
    let (order, size) = label.strip_prefix("order,")?.split_once(',')?;
    let (reverse, local) = match order {
        "forward" => (false, true),
        "reverse" => (true, true),
        "exact" => (true, false),
        _ => return None,
    };
    let (_, size) = workload("grid", size)?;
    Some((size, reverse, local))
}

#[test]
fn order_changes_only_the_requested_variable() {
    let size = UVec2::new(2560, 1440);
    assert_eq!(
        order_options("order,forward,1440"),
        Some((size, false, true))
    );
    assert_eq!(
        order_options("order,reverse,1440"),
        Some((size, true, true))
    );
    assert_eq!(order_options("order,exact,1440"), Some((size, true, false)));
    assert!(order_options("order,reverse,8k").is_none());
}

pub enum ResizeTrial {
    Grid {
        scene: Scene,
        side: u32,
        budget: BudgetPolicy,
        sizes: [UVec2; 3],
    },
    Overlap,
}

// Match the full label before selecting either a 4K target or a larger pool.
// Legacy 1080p cases also accept a bare resize label.
pub fn resize_trial(label: &str) -> Option<ResizeTrial> {
    let (scan, rest) = match label.split_once(',')? {
        ("resize", _) => ("", label),
        (scan @ ("region" | "listed" | "masked"), rest) => (scan, rest),
        _ => return None,
    };
    let (mode, target) = rest.split_once(',')?;
    let (scene, side) = match target {
        "single,8" => (Scene::Single, 8),
        "full,4" => (Scene::Full, 4),
        "partial,8" => (Scene::Partial, 8),
        "overlap,8" if mode == "resize" => return Some(ResizeTrial::Overlap),
        _ => return None,
    };
    let (budget, sizes) = match mode {
        "resize" => (BudgetPolicy::Fixed, [SMALL, HD, SMALL]),
        "resize4k" | "tiered4k" => {
            let required = if scene == Scene::Single {
                "region"
            } else {
                "masked"
            };
            if scan != required {
                return None;
            }
            let budget = if mode == "tiered4k" {
                BudgetPolicy::ResolutionAware
            } else {
                BudgetPolicy::Fixed
            };
            (budget, [HD, SIZE_4K, HD])
        }
        _ => return None,
    };
    Some(ResizeTrial::Grid {
        scene,
        side,
        budget,
        sizes,
    })
}

#[test]
fn larger_budget_requires_explicit_opt_in() {
    let grid = |label: &str| {
        let Some(ResizeTrial::Grid { budget, sizes, .. }) = resize_trial(label) else {
            panic!("expected a grid resize for {label}");
        };
        (budget, sizes)
    };
    for label in ["resize,single,8", "masked,resize,full,4"] {
        let (policy, sizes) = grid(label);
        assert_eq!(sizes, [SMALL, HD, SMALL]);
        assert_eq!(policy.pool_bytes(SIZE_4K), FIXED_POOL_BYTES);
    }
    let (control, sizes) = grid("region,resize4k,single,8");
    let (tiered, trial) = grid("region,tiered4k,single,8");
    assert_eq!(sizes, [HD, SIZE_4K, HD]);
    assert_eq!(trial, sizes);
    assert_eq!(control.pool_bytes(sizes[1]), FIXED_POOL_BYTES);
    assert_eq!(tiered.pool_bytes(trial[1]), 4 * FIXED_POOL_BYTES);
}

#[test]
fn reject_unsupported_resize_combinations_before_setup() {
    for label in [
        "tiered4k,single,8",
        "masked,tiered4k,single,8",
        "region,resize4k,partial,8",
        "listed,tiered4k,full,4",
        "masked,resize4k,overlap,8",
        "masked,resize,full,8",
        "region,resize,single,8,4k",
    ] {
        assert!(resize_trial(label).is_none(), "{label}");
    }
    assert!(matches!(
        resize_trial("listed,resize,overlap,8"),
        Some(ResizeTrial::Overlap)
    ));
    assert!(matches!(
        resize_trial("masked,tiered4k,full,4"),
        Some(ResizeTrial::Grid {
            scene: Scene::Full,
            side: 4,
            budget: BudgetPolicy::ResolutionAware,
            ..
        })
    ));
}
