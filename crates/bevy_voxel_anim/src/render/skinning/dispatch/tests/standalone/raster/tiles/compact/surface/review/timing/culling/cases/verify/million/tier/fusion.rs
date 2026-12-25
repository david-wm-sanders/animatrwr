//! 4C. Compare split actor counts, fused projection and split range counts.
//! Keep direct scatter and the checked wave block totals installed throughout.
use super::*;
use scale::atlas::live::waves::{ScanVariants, verify_scan};
use table::fusion::Variants;

fn range_table(batch: &mut Batch) -> &mut table::Table {
    let Projection::Table(table) = &mut batch.projection else {
        unreachable!()
    };
    table
}

#[test]
#[ignore = "Plan 38 supervised range projection and tile counting"]
fn profile_wave_fusion() {
    profile(|app, pipes| {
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
        let gpu = &pipes.renderer.gpu;
        let mut runner = Runner::new(&tier, pipes, trial);
        let live = &mut runner.stream.live;
        ScanVariants::new(gpu, live).select(live, 2);
        verify_scan(gpu, live);
        let counts = CountVariants::new(gpu, live, &runner.scratch.records[0]);
        let passes = runner
            .batches
            .iter_mut()
            .map(|batch| Variants::new(gpu, &runner.stream, &runner.scratch, range_table(batch)))
            .collect::<Vec<_>>();
        let mut run = |path: usize, pilot: bool| {
            // A/B: existing actor count. C/D: fuse. E/F: count over
            // the same ranges as C/D. Each pair uses direct then cap 2.
            let grouped = path % 2 == 1;
            runner.fused = matches!(path, 2 | 3);
            counts.select(&mut runner.stream.live, if grouped { 2 } else { 0 });
            for (batch, variants) in runner.batches.iter_mut().zip(&passes) {
                variants.select(range_table(batch), runner.fused, path >= 4, grouped);
            }
            runner.run(app, pipes, &tier, trial, pilot);
        };
        if std::env::var_os("RWR_FUSION_PILOT").is_some() {
            for path in 0..6 {
                eprintln!("wave_trial,0,{path},true");
                run(path, true);
            }
        } else {
            // Each path occupies each position once and follows every other path once.
            let orders =
                std::array::from_fn::<_, 6, _>(|i| [0, 1, 5, 2, 4, 3].map(|p| (p + i) % 6));
            waves::compare(&orders, run);
        }
    });
}
