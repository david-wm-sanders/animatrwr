//! 4C. Compare split actor counts, fused projection and split range counts.
//! 4D. Hold the automatic fused counter fixed and vary scatter alone.
//! 4E. Hold both 4D choices fixed and vary the point-list addresses.
//! Stage 5 compares the whole strategy with the portable path.
mod strategy;
use super::*;
use scale::atlas::live::{
    Live,
    waves::{ScanVariants, verify_scan},
};
use table::fusion::Variants;

pub(super) fn range_table(batch: &mut Batch) -> &mut table::Table {
    let Projection::Table(table) = &mut batch.projection else {
        unreachable!()
    };
    table
}

fn workload() -> (Tier, Trial) {
    let mut tier = waves::workload();
    let &[trial] = tier.trials.as_slice() else {
        panic!("select one range trial")
    };
    assert_eq!(trial.batch, Some(table::Dispatch::Ranges));
    assert!(matches!(
        trial.style,
        Style::Standard | Style::StandardReject
    ));
    assert!(std::env::var_os("RWR_TIER_BINS").is_none());
    tier.style = trial.style;
    if let Ok(value) = std::env::var("RWR_WAVE_SIGNALS") {
        signals::set_camera(&mut tier, &value);
    }
    (tier, trial)
}

fn setup(pipes: &Pipelines) -> (Tier, Trial, Runner, Vec<Variants>) {
    let (tier, trial) = workload();
    let (runner, passes) = setup_for(pipes, &tier, trial);
    (tier, trial, runner, passes)
}

fn setup_for(pipes: &Pipelines, tier: &Tier, trial: Trial) -> (Runner, Vec<Variants>) {
    let gpu = &pipes.renderer.gpu;
    let mut runner = Runner::new(tier, pipes, trial);
    let live = &mut runner.stream.live;
    ScanVariants::new(gpu, live).select(live, 2);
    if !matches!(tier.review, Review::Offscreen { .. }) {
        verify_scan(gpu, live);
    }
    let passes = projectors(gpu, &mut runner);
    (runner, passes)
}

fn projectors(gpu: &RenderResources, runner: &mut Runner) -> Vec<Variants> {
    runner
        .batches
        .iter_mut()
        .map(|batch| Variants::new(gpu, &runner.stream, &runner.scratch, range_table(batch)))
        .collect()
}

fn compare<const N: usize>(orders: &[[usize; N]], mut run: impl FnMut(usize, bool)) {
    if std::env::var_os("RWR_FUSION_PILOT").is_some() {
        for path in 0..N {
            eprintln!("wave_trial,0,{path},true");
            run(path, true);
        }
    } else {
        waves::compare(orders, run);
    }
}

#[test]
#[ignore = "Plan 38 supervised range projection and tile counting"]
fn profile_wave_fusion() {
    profile(|app, pipes| {
        let (tier, trial, mut runner, passes) = setup(pipes);
        let counts = CountVariants::new(
            &pipes.renderer.gpu,
            &runner.stream.live,
            &runner.scratch.records[0],
        );
        // Each path occupies each position once and follows every other path once.
        let orders = std::array::from_fn::<_, 6, _>(|i| [0, 1, 5, 2, 4, 3].map(|p| (p + i) % 6));
        compare(&orders, |path, pilot| {
            // A/B: existing actor count. C/D: fuse. E/F: count over
            // the same ranges as C/D. Each pair uses direct then cap 2.
            let grouped = path % 2 == 1;
            runner.fused = matches!(path, 2 | 3);
            counts.select(&mut runner.stream.live, if grouped { 2 } else { 0 });
            for (batch, variants) in runner.batches.iter_mut().zip(&passes) {
                variants.select(range_table(batch), runner.fused, path >= 4, grouped);
            }
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

#[test]
#[ignore = "Plan 38 supervised automatic selection with range fusion"]
fn profile_adaptive_fusion() {
    use selector::Mode::{Auto, Density, Direct, Grouped};
    profile(|app, pipes| {
        let (tier, trial, mut runner, passes) = setup(pipes);
        runner.fused = true;
        let mut bins = Some(selector::Bins::fused(passes));
        let orders = [[0, 1, 3, 2], [1, 2, 0, 3], [2, 3, 1, 0], [3, 0, 2, 1]];
        compare(&orders.repeat(2), |path, pilot| {
            let mode = [Auto, Direct, Grouped, Density(4)][path];
            let selector = bins.as_mut().unwrap();
            selector.mode = mode;
            // Timed C and D install once before the clocks, as in 4C.
            // Pilots check the installed handles on every page for all paths.
            let fixed = !pilot && matches!(mode, Direct | Grouped);
            if fixed {
                for (i, batch) in runner.batches.iter_mut().enumerate() {
                    selector.select(&mut runner.stream.live, batch, i, None);
                }
            } else {
                std::mem::swap(&mut runner.bins, &mut bins);
            }
            runner.run(app, pipes, &tier, trial, pilot);
            if !fixed {
                std::mem::swap(&mut runner.bins, &mut bins);
            }
        });
    });
}

#[derive(Clone, Copy)]
enum Scatter {
    Direct,
    FollowCount,
    Grouped,
}

impl Scatter {
    fn grouped(self, count_grouped: bool) -> bool {
        match self {
            Self::Direct => false,
            Self::FollowCount => count_grouped,
            Self::Grouped => true,
        }
    }
}

// All projection batches share one resident scatter workspace. A page can
// keep its previous projector even when the preceding page changed scatter.
pub(super) struct ScatterTrial {
    passes: ScatterVariants,
    policy: Scatter,
}

impl ScatterTrial {
    pub(super) fn select(&self, live: &mut Live, count_grouped: bool) {
        self.passes.select(live, self.policy.grouped(count_grouped));
    }

    pub(super) fn report(&self, live: &Live, count_grouped: bool, step: usize, page: usize) {
        let grouped = self.passes.selected(live);
        assert_eq!(grouped, self.policy.grouped(count_grouped));
        eprintln!("scatter_choice,{step},{page},{grouped}");
    }
}

#[test]
fn only_adaptive_scatter_follows_the_page_counter() {
    let pages = [false, true, true, false, false, false, true, true];
    for policy in [Scatter::Direct, Scatter::FollowCount, Scatter::Grouped] {
        let expected = match policy {
            Scatter::Direct => [false; 8],
            Scatter::FollowCount => pages,
            Scatter::Grouped => [true; 8],
        };
        assert_eq!(pages.map(|grouped| policy.grouped(grouped)), expected);
    }
}

#[test]
#[ignore = "Plan 38 supervised scatter with automatic fused counting"]
fn profile_fused_scatter() {
    profile(|app, pipes| {
        let (tier, trial, mut runner, passes) = setup(pipes);
        runner.fused = true;
        let mut bins = selector::Bins::fused(passes);
        bins.scatter = Some(ScatterTrial {
            passes: ScatterVariants::for_fusion(
                &pipes.renderer.gpu,
                &runner.stream.live,
                &runner.scratch.records[0],
            ),
            policy: Scatter::Direct,
        });
        runner.bins = Some(bins);
        // All permutations balance position and the preceding path.
        let orders = balanced_orders();
        compare(&orders, |path, pilot| {
            let scatter = runner.bins.as_mut().unwrap().scatter.as_mut().unwrap();
            scatter.policy = [Scatter::Direct, Scatter::FollowCount, Scatter::Grouped][path];
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

fn balanced_orders() -> [[usize; 3]; 6] {
    [
        [0, 1, 2],
        [2, 1, 0],
        [1, 2, 0],
        [0, 2, 1],
        [2, 0, 1],
        [1, 0, 2],
    ]
}

#[test]
#[ignore = "Plan 38 supervised global offset comparison"]
fn profile_tile_offsets() {
    use scale::atlas::live::stream::offsets::OffsetVariants;
    profile(|app, pipes| {
        let (tier, trial, mut runner, passes) = setup(pipes);
        assert!(matches!(trial.traversal, Traversal::Packed));
        runner.fused = true;
        runner.bins = Some(selector::Bins::fused(passes));
        let gpu = &pipes.renderer.gpu;
        let variants = OffsetVariants::new(gpu, &runner.stream.live, &runner.scratch.records[0]);
        let orders = offset_orders();
        compare(&orders, |path, pilot| {
            let live = &mut runner.stream.live;
            let passes = variants.select(live, path);
            if pilot {
                verify_scan(gpu, live);
            }
            runner.bins.as_mut().unwrap().scatter = Some(ScatterTrial {
                passes,
                policy: Scatter::FollowCount,
            });
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

fn offset_orders() -> [[usize; 3]; 6] {
    // Move each path to a different time slot on the second run
    // while preserving all six permutations. A/A stays on the control.
    let orders = balanced_orders();
    if std::env::var_os("RWR_ROTATE_OFFSETS").is_some() {
        orders.map(|order| order.map(|path| (path + 1) % 3))
    } else {
        orders
    }
}
