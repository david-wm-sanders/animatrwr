//! 4C. Compare split actor counts, fused projection and split range counts.
//! Keep direct scatter and the checked wave block totals installed throughout.
use super::*;
use scale::atlas::live::waves::{ScanVariants, verify_scan};
use table::fusion::Variants;

pub(super) fn range_table(batch: &mut Batch) -> &mut table::Table {
    let Projection::Table(table) = &mut batch.projection else {
        unreachable!()
    };
    table
}

fn setup(pipes: &Pipelines) -> (Tier, Trial, Runner, Vec<Variants>) {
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
    let gpu = &pipes.renderer.gpu;
    let mut runner = Runner::new(&tier, pipes, trial);
    let live = &mut runner.stream.live;
    ScanVariants::new(gpu, live).select(live, 2);
    verify_scan(gpu, live);
    let passes = runner
        .batches
        .iter_mut()
        .map(|batch| Variants::new(gpu, &runner.stream, &runner.scratch, range_table(batch)))
        .collect::<Vec<_>>();
    (tier, trial, runner, passes)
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
