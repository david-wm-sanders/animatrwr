//! Plan 38, 3B.6. Choose once per view and resident page, before counting.
//! Keep grouped writes and parallel totals independent for the controls.
use super::*;
use scale::atlas::{
    Request,
    live::{PageLoad, waves::BinVariants},
};

const GROUP_AT: u32 = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Portable,
    SerialGrouped,
    Direct,
    Grouped,
    Auto,
    Density(u32),
}

impl Mode {
    pub(super) fn parse(input: &str) -> Self {
        match input {
            "portable" => Self::Portable,
            "serial-grouped" => Self::SerialGrouped,
            "direct" => Self::Direct,
            "grouped" => Self::Grouped,
            "auto" => Self::Auto,
            "density-1" => Self::Density(1),
            "density-2" => Self::Density(2),
            "density-4" => Self::Density(4),
            "density-8" => Self::Density(8),
            _ => panic!("unknown RWR_TIER_BINS {input}"),
        }
    }

    fn grouped(self, load: Option<PageLoad>) -> bool {
        match self {
            Self::Auto => load.is_some_and(|s| s.points >= GROUP_AT),
            Self::Density(minimum) => load.is_some_and(|s| {
                s.points >= GROUP_AT
                    && s.tiles > 0
                    && u64::from(s.points) >= u64::from(minimum) * u64::from(s.tiles)
            }),
            Self::Grouped | Self::SerialGrouped => true,
            Self::Portable | Self::Direct => false,
        }
    }

    fn wave(self) -> bool {
        matches!(
            self,
            Self::Direct | Self::Grouped | Self::Auto | Self::Density(_)
        )
    }
}

enum Counters {
    Split(BinVariants),
    Fused(Vec<table::fusion::Variants>),
}

pub(super) struct Bins {
    variants: Option<Counters>,
    pub(super) mode: Mode,
    pub(super) scatter: Option<fusion::ScatterTrial>,
}

impl Bins {
    pub(super) fn estimate(&self) -> Estimate {
        match (&self.variants, self.mode) {
            (Some(_), Mode::Auto) => Estimate::Points,
            (Some(_), Mode::Density(_)) => Estimate::Density,
            _ => Estimate::Off,
        }
    }

    pub(super) fn fused(pages: Vec<table::fusion::Variants>) -> Self {
        Self {
            variants: Some(Counters::Fused(pages)),
            scatter: None,
            mode: Mode::Auto,
        }
    }

    // Restore the original split projection after a fused trial without
    // allocating another set of resident page buffers.
    pub(super) fn restore_split(&self, batches: &mut [Batch]) {
        let Some(Counters::Fused(pages)) = &self.variants else {
            unreachable!()
        };
        assert_eq!(pages.len(), batches.len());
        for (page, batch) in pages.iter().zip(batches) {
            page.select(fusion::range_table(batch), false, false, false);
        }
    }

    pub(super) fn select(
        &mut self,
        live: &mut Live,
        batch: &mut Batch,
        page: usize,
        load: Option<PageLoad>,
    ) {
        let grouped = self.mode.grouped(load);
        match &mut self.variants {
            Some(Counters::Split(variants)) => variants.select(live, grouped, self.mode.wave()),
            Some(Counters::Fused(pages)) => {
                pages[page].select_fused(fusion::range_table(batch), grouped);
            }
            None => {}
        }
        if let Some(scatter) = &self.scatter {
            scatter.select(live, grouped);
        }
    }

    pub(super) fn report(
        &self,
        step: usize,
        page: usize,
        plan: &Plan,
        scene: &Scene,
        batch: &Batch,
        live: &Live,
    ) {
        let actual = count(scene.counts(1).1);
        let estimate = self.estimate();
        let tiles = if estimate == Estimate::Density {
            let tiles = plan.visible_tiles(|slot| scene.visible.has(1, slot));
            eprintln!("density,{step},{page},{actual},{tiles}");
            tiles
        } else {
            0
        };
        assert_eq!(
            plan.visible,
            (estimate != Estimate::Off).then_some(PageLoad {
                points: actual,
                tiles
            })
        );
        let supported = self.variants.is_some();
        let (grouped, wave) = match &self.variants {
            Some(Counters::Split(variants)) => variants.selected(),
            Some(Counters::Fused(pages)) => {
                let Projection::Table(table) = &batch.projection else {
                    unreachable!()
                };
                (pages[page].fused_grouped(table), true)
            }
            None => (false, false),
        };
        assert_eq!(grouped, supported && self.mode.grouped(plan.visible));
        assert_eq!(wave, supported && self.mode.wave());
        if let Some(scatter) = &self.scatter {
            scatter.report(live, grouped, step, page);
        }
        let reason = match (supported, plan.visible) {
            (false, _) => "unsupported",
            (true, None) => "forced",
            _ if actual < GROUP_AT => "below",
            _ if grouped => "at-or-above",
            _ => "sparse",
        };
        eprintln!("bin_choice,{step},{page},{actual},{grouped},{wave},{reason}");
    }
}

impl Runner {
    pub(super) fn configure_bins(&mut self, pipes: &Pipelines, mode: Mode) {
        assert!(!self.fused);
        for flag in ["RWR_WAVE_COUNT", "RWR_WAVE_AUDIT"] {
            assert!(std::env::var_os(flag).is_none(), "conflicting {flag}");
        }
        let variants = BinVariants::new(
            &pipes.renderer.gpu,
            &self.stream.live,
            &self.scratch.records[0],
        );
        if variants.is_none() {
            eprintln!("bin_fallback,no subgroups");
        }
        self.bins = Some(Bins {
            variants: variants.map(Counters::Split),
            scatter: None,
            mode,
        });
    }
}

#[test]
fn threshold_is_inclusive_and_stateless() {
    for (size, expected) in [
        (None, false),
        (Some(0), false),
        (Some(32767), false),
        (Some(32768), true),
        (Some(1_000_000), true),
        (Some(1), false),
    ] {
        let size = size.map(|points| PageLoad { points, tiles: 1 });
        assert_eq!(Mode::Density(2).grouped(size), expected);
        assert_eq!(Mode::Auto.grouped(size), expected);
        assert!(Mode::Grouped.grouped(size));
        assert!(!Mode::Direct.grouped(size));
    }
    let fallback = Bins {
        variants: None,
        scatter: None,
        mode: Mode::Auto,
    };
    assert_eq!(fallback.estimate(), Estimate::Off);
    assert!(!Mode::SerialGrouped.wave());
    assert!(Mode::Auto.wave());
}

#[test]
fn each_camera_counts_only_its_own_visible_instances() {
    let view = |size, fov: f32| {
        let mut camera = Camera::new(size, Vec3::ZERO, Vec3::Z * 10.);
        camera.projection.fov = fov.to_radians();
        View::new(camera, vec![true; 2])
    };
    // First box straddles the near plane. Only the wider view sees
    // the second copy of this point cloud.
    let actors = [Vec3::Z * 9.9, Vec3::X * 7.].map(|translation| Character {
        world: GlobalTransform::from_translation(translation),
        bounds: Some(Aabb::from_min_max(Vec3::splat(-0.2), Vec3::splat(0.2))),
    });
    let views = [view(HD, 20.), view(HD * 2, 70.), view(HD, 70.)];
    let mask = Masks::build(&views, &actors, true);
    assert!(mask.has(0, 1));
    for (view, expected) in [false, true, true].into_iter().enumerate() {
        assert!(mask.has(view + 1, 0));
        let mut sum = PageLoad::default();
        for slot in 0..2 {
            // Two pixels straddle both tile boundaries. Four tiles per actor
            // even when two visible actors occupy the same screen pixels.
            let request = Request {
                actor: count(slot),
                points: GROUP_AT / 2,
                pixels: bevy::math::URect::new(7, 7, 9, 9),
            };
            Estimate::Density.accumulate(&mut sum, &mask, view, slot, &request);
        }
        assert_eq!(sum.tiles, if expected { 8 } else { 4 });
        assert_eq!(Mode::Auto.grouped(Some(sum)), expected);
    }
}

#[test]
fn density_gate_includes_equality_and_rejects_empty_or_sparse_pages() {
    for (tiles, expected) in [
        (0, false),
        (GROUP_AT / 2, true),
        (GROUP_AT / 2 + 1, false),
        (u32::MAX, false),
    ] {
        let load = Some(PageLoad {
            points: GROUP_AT,
            tiles,
        });
        assert_eq!(Mode::Density(2).grouped(load), expected);
        assert!(Mode::Auto.grouped(load));
    }
}

#[test]
fn fused_choices_follow_page_load_and_reset_at_each_pose() {
    // The same roster size can be close or distant. Revisit the sparse page
    // after a dense one and ensure an empty page cannot inherit its choice.
    let decide = |mode: Mode| {
        [Some(8193), Some(8192), None, Some(8193)].map(|tiles| {
            mode.grouped(tiles.map(|tiles| PageLoad {
                points: GROUP_AT,
                tiles,
            }))
        })
    };
    assert_eq!(decide(Mode::Auto), [true, true, false, true]);
    assert_eq!(decide(Mode::Density(4)), [false, true, false, false]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Estimate {
    Off,
    Points,
    Density,
}

impl Estimate {
    // Row zero is the skinning union. Count each visible instance in this
    // view once, using its own clipped and padded surface allocation.
    pub(super) fn accumulate(
        self,
        load: &mut PageLoad,
        mask: &Masks,
        view: usize,
        slot: usize,
        request: &Request,
    ) {
        if self != Self::Off && mask.has(view + 1, slot) {
            load.points += request.points;
            if self == Self::Density {
                load.tiles += request.tile_span().element_product();
            }
        }
    }
}

// Compare serial and wave totals with each write method. The last
// three paths isolate selection overhead with the same wave scan.
const PATHS: [Mode; 5] = [
    Mode::Portable,
    Mode::SerialGrouped,
    Mode::Direct,
    Mode::Grouped,
    Mode::Auto,
];

#[test]
#[ignore = "Plan 38 supervised combined scan and automatic selection comparison"]
fn profile_wave_selector() {
    profile(|app, pipes| {
        let orders = std::array::from_fn::<_, 10, _>(|i| {
            let mut order = [0, 1, 4, 2, 3].map(|v| (v + i / 2) % 5);
            if i % 2 == 1 {
                order.reverse();
            }
            order
        });
        compare_paths(app, pipes, PATHS, &orders);
    });
}

#[test]
#[ignore = "Plan 38 supervised secondary density comparison"]
fn profile_wave_density() {
    profile(|app, pipes| {
        let mode = Mode::parse(&std::env::var("RWR_TIER_BINS").unwrap());
        assert!(matches!(mode, Mode::Density(_)));
        let orders = [[0, 1, 3, 2], [1, 2, 0, 3], [2, 3, 1, 0], [3, 0, 2, 1]];
        compare_paths(
            app,
            pipes,
            [Mode::Auto, Mode::Direct, Mode::Grouped, mode],
            &orders.repeat(2),
        );
    });
}

fn compare_paths<const N: usize>(
    app: &mut App,
    pipes: &Pipelines,
    paths: [Mode; N],
    orders: &[[usize; N]],
) {
    let mut tier = waves::workload();
    let &[trial] = tier.trials.as_slice() else {
        panic!("select one style")
    };
    assert_eq!(trial.style.layers(), 1);
    tier.style = trial.style;
    if let Ok(value) = std::env::var("RWR_WAVE_SIGNALS") {
        signals::set_camera(&mut tier, &value);
    }
    let mut runner = Runner::new(&tier, pipes, trial);
    runner.configure_bins(pipes, Mode::Auto);
    assert!(
        runner.bins.as_ref().unwrap().variants.is_some(),
        "comparison requires subgroup support"
    );
    waves::compare(orders, |path, pilot| {
        runner.bins.as_mut().unwrap().mode = paths[path];
        runner.run(app, pipes, &tier, trial, pilot);
    });
}
