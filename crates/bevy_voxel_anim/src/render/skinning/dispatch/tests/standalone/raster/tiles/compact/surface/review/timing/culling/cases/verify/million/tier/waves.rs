//! Plan 38. Keep each queue and scan comparison on one device. Only the
//! pilots read intermediate buffers. The timing rows include the entire frame.
use super::*;
use scale::atlas::live::waves::{QueueVariants, ScanVariants, verify_scan};

pub(super) fn compare<const P: usize>(orders: &[[usize; P]], mut run: impl FnMut(usize, bool)) {
    let mut trial = |block, path, pilot| {
        eprintln!("wave_trial,{block},{path},{pilot}");
        run(path, pilot);
    };
    for path in 0..P {
        trial(0, path, true);
    }
    for _ in 0..8 {
        trial(0, 0, false);
    }
    for (block, order) in orders.iter().enumerate() {
        for &path in order {
            trial(block + 1, path, false);
        }
    }
}

pub(super) fn workload() -> Tier {
    for flag in ["RWR_WAVE_COUNT", "RWR_WAVE_AUDIT", "RWR_TIER_PILOT"] {
        assert!(std::env::var_os(flag).is_none());
    }
    assert!(std::env::var_os("RWR_SAMPLE_WORK").is_some());
    let tier = Tier::load();
    assert!(tier.trials.iter().all(|t| t.breakdown && !t.fused));
    tier
}

#[test]
#[ignore = "Plan 38 supervised Standard contour queue comparison"]
fn profile_wave_queue() {
    profile(|app, pipes| {
        let mut tier = workload();
        let &[reject, compact] = tier.trials.as_slice() else {
            panic!("use sC")
        };
        assert!(reject.style == Style::StandardReject && compact.style == Style::StandardCompact);
        // Match profile_tier. Keeping both pages resident changed the Vulkan
        // partial-grid result. Only the two append methods share a runner.
        let mut early = None;
        let mut queued = None;
        // 0 early rejection, 1 individual appends, 2 one reservation per wave.
        compare(
            &[
                [0, 1, 2],
                [2, 1, 0],
                [1, 2, 0],
                [0, 2, 1],
                [2, 0, 1],
                [1, 0, 2],
            ],
            |path, pilot| {
                if path == 0 {
                    queued = None;
                    tier.style = reject.style;
                    let runner = early.get_or_insert_with(|| Runner::new(&tier, pipes, reject));
                    runner.run(app, pipes, &tier, reject, pilot);
                } else {
                    early = None;
                    tier.style = compact.style;
                    let (runner, variants) = queued.get_or_insert_with(|| {
                        let runner = Runner::new(&tier, pipes, compact);
                        let variants = QueueVariants::new(&pipes.renderer.gpu, &runner.stream.live);
                        (runner, variants)
                    });
                    variants.select(&mut runner.stream.live, path == 2);
                    runner.run(app, pipes, &tier, compact, pilot);
                }
            },
        );
    });
}

#[test]
#[ignore = "Plan 38 supervised checked scan comparison"]
fn profile_wave_scan() {
    profile(|app, pipes| {
        let mut tier = workload();
        let &[trial] = tier.trials.as_slice() else {
            panic!("use s")
        };
        assert_eq!(trial.style, Style::StandardReject);
        tier.style = trial.style;
        let mut runner = Runner::new(&tier, pipes, trial);
        let gpu = &pipes.renderer.gpu;
        let variants = ScanVariants::new(gpu, &runner.stream.live);
        // Bit 0 replaces the local scan. Bit 1 replaces serial block totals.
        // Balanced positions and first-order neighbours, repeated twice.
        let orders = [[0, 1, 3, 2], [1, 2, 0, 3], [2, 3, 1, 0], [3, 0, 2, 1]];
        compare(&orders.repeat(2), |path, pilot| {
            variants.select(&mut runner.stream.live, path);
            if pilot {
                verify_scan(gpu, &runner.stream.live);
            }
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}
