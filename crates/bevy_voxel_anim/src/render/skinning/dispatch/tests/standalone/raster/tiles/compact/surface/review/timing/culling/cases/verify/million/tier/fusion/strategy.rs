//! Stage 5. Compare complete strategies in the same allocation. Separate
//! device runs prove the fallback without compiling unsupported shaders.
use super::*;
use bevy::render::{renderer::initialize_renderer, settings::WgpuSettings};
use scale::atlas::live::stream::offsets::OffsetVariants;
use wgpu::Features;

// Keep the complete Stage 5 A path active. Each control takes each order
// position once. Reverse the rows on the second run to balance carry-over.
#[test]
#[ignore = "Plan 38 supervised Standard contour cost study"]
fn profile_contour_cost() {
    use scale::atlas::live::stream::Pass;

    assert!(std::env::var_os("RWR_CONTOUR_COST").is_some());
    profile_with_device(device, |app, pipes| {
        let (tier, trial) = workload();
        let mut runner = strategy_a(pipes, &tier, trial);
        let reverse = std::env::var_os("RWR_REVERSE_CONTOURS").is_some();
        let orders = std::array::from_fn::<_, 5, _>(|i| {
            let mut order = [0, 1, 4, 2, 3].map(|j| (i + j) % 5);
            if reverse {
                order.reverse();
            }
            order
        });
        compare(&orders, |path, pilot| {
            runner.stream.delivery = [
                Pass::Standard,
                Pass::Copy,
                Pass::Store,
                Pass::Body,
                Pass::Staged,
            ][path];
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

fn strategy_a(pipes: &Pipelines, tier: &Tier, trial: Trial) -> Runner {
    let (mut runner, passes) = setup_for(pipes, tier, trial);
    let gpu = &pipes.renderer.gpu;
    let offsets = OffsetVariants::new(gpu, &runner.stream.live, &runner.scratch.records[0]);
    let mut bins = selector::Bins::fused(passes);
    bins.scatter = Some(ScatterTrial {
        passes: offsets.select(&mut runner.stream.live, 1),
        policy: Scatter::FollowCount,
    });
    runner.bins = Some(bins);
    runner.fused = true;

    runner
}

// Allocate for the larger path before timing. The dispatch comparison
// swaps in early rejection for A. Both searches use the same dispatch.
#[test]
#[ignore = "Plan 38 supervised Standard contour dispatch or neighbourhood comparison"]
fn profile_contour_compare() {
    profile_with_device(device, |app, pipes| {
        let (mut tier, mut trial) = workload();
        let mode = std::env::var("RWR_CONTOUR_COMPARE").unwrap();
        match mode.as_str() {
            "queue" | "ring-queue" | "queued-search" => {
                assert_eq!(trial.style, Style::StandardReject);
                tier.style = Style::StandardCompact;
                trial.style = tier.style;
                trial.label = "standard-compact-ranges";
            }
            "search" => {}
            _ => panic!("select queue, ring-queue, search or queued-search"),
        }
        let mut runner = strategy_a(pipes, &tier, trial);
        let mut orders = [[0, 1], [1, 0], [1, 0], [0, 1]];
        if std::env::var_os("RWR_REVERSE_CONTOURS").is_some() {
            for pair in &mut orders {
                pair.reverse();
            }
        }
        compare(&orders, |path, pilot| {
            let alternate = if matches!(mode.as_str(), "queue" | "ring-queue") {
                path == 0
            } else {
                path == 1
            };
            runner.stream.live.select_contour(alternate);
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

fn device() -> RenderResources {
    let waves = Features::SUBGROUP | Features::SUBGROUP_BARRIER | Features::SUBGROUP_VERTEX;
    let disabled = match std::env::var("RWR_STRATEGY_DISABLE").as_deref() {
        Err(std::env::VarError::NotPresent) => Features::empty(),
        Ok("waves") => waves,
        Ok("all") => {
            waves
                | Features::SHADER_INT64
                | Features::TEXTURE_INT64_ATOMIC
                | Features::SHADER_INT64_ATOMIC_ALL_OPS
                | Features::SHADER_INT64_ATOMIC_MIN_MAX
        }
        _ => panic!("expected waves or all"),
    };
    let settings = WgpuSettings {
        disabled_features: (!disabled.is_empty()).then_some(disabled),
        ..default()
    };
    let gpu = bevy::tasks::block_on(initialize_renderer(
        settings.backends.unwrap(),
        None,
        &settings,
    ));
    assert!(!gpu.0.features().intersects(disabled));
    eprintln!(
        "strategy_device,{:?},{:?},{disabled:?}",
        gpu.3.get_info(),
        settings.dx12_shader_compiler
    );
    gpu
}

#[test]
#[ignore = "Plan 38 supervised strategy review and forced fallback"]
fn profile_wave_strategy() {
    profile_with_device(device, |app, pipes| {
        let (tier, mut trial) = workload();
        let gpu = &pipes.renderer.gpu;
        let enabled = gpu.0.features();
        if !enabled.contains(Features::SHADER_INT64 | Features::SHADER_INT64_ATOMIC_ALL_OPS) {
            trial.traversal = Traversal::Split;
        }
        let mut runner = Runner::new(&tier, pipes, trial);
        if !enabled.contains(Features::SUBGROUP) || matches!(trial.traversal, Traversal::Split) {
            assert!(std::env::var_os("RWR_FUSION_PILOT").is_some());
            runner.configure_bins(pipes, selector::Mode::Auto);
            verify_scan(gpu, &runner.stream.live);
            runner.run(app, pipes, &tier, trial, true);
            return;
        }

        let scans = ScanVariants::new(gpu, &runner.stream.live);
        let offsets = OffsetVariants::new(gpu, &runner.stream.live, &runner.scratch.records[0]);
        let mut adaptive = Some(selector::Bins::fused(projectors(gpu, &mut runner)));
        // 0: split portable. 1: 4E A. 2: 4D with explicit global offsets.
        compare(&offset_orders(), |path, pilot| {
            runner.fused = path != 0;
            let live = &mut runner.stream.live;
            scans.select(live, if runner.fused { 2 } else { 0 });
            let scatter = offsets.select(live, usize::from(path == 1));
            if pilot {
                verify_scan(gpu, live);
            }
            let bins = adaptive.as_mut().unwrap();
            if runner.fused {
                bins.scatter = Some(ScatterTrial {
                    passes: scatter,
                    policy: Scatter::FollowCount,
                });
                std::mem::swap(&mut runner.bins, &mut adaptive);
            } else {
                bins.restore_split(&mut runner.batches);
                scatter.select(live, false);
            }
            runner.run(app, pipes, &tier, trial, pilot);
            if runner.fused {
                std::mem::swap(&mut runner.bins, &mut adaptive);
            }
        });
    });
}
