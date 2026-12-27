//! Stage 5. Compare complete strategies in the same allocation. Separate
//! device runs prove the fallback without compiling unsupported shaders.
mod view;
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
    let offsets = OffsetVariants::for_tiles(
        gpu,
        &runner.stream.live,
        &runner.scratch.records[0],
        tier.raster,
    );
    let mut bins = selector::Bins::fused(passes);
    bins.scatter = Some(ScatterTrial {
        passes: offsets.select(&mut runner.stream.live, 1),
        policy: Scatter::FollowCount,
    });
    runner.bins = Some(bins);
    runner.fused = true;

    runner
}

// 7C scales only the viewport. The fixed-density tier would change both
// point count and framing. Preflight and GPU runs must plan the same view.
fn contour_workload() -> (Tier, Trial) {
    let (mut tier, trial) = workload();
    if std::env::var_os("RWR_CONTOUR_4K").is_some() {
        assert_eq!(tier.size, HD);
        assert_eq!(tier.pages, 1);
        tier.size = HD * 2;
    }
    eprintln!(
        "contour_view,{},{},{}",
        tier.size.x,
        tier.size.y,
        tier.case.fixture.jobs.len()
    );
    (tier, trial)
}

#[test]
#[ignore = "CPU-only capacity check for Standard contour comparisons"]
fn preflight_contour_search() {
    let (tier, _) = contour_workload();
    let limits = wgpu::Limits {
        max_storage_buffer_binding_size: CEILING,
        max_buffer_size: CEILING,
        ..default()
    };
    tier.capacity(&limits);
}

// Allocate for the larger path before timing. The dispatch comparison
// swaps in early rejection for A. Both searches use the same dispatch.
#[test]
#[ignore = "Plan 38 supervised Standard contour dispatch or neighbourhood comparison"]
fn profile_contour_compare() {
    profile_with_device(device, |app, pipes| {
        let (mut tier, mut trial) = contour_workload();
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
        // Use the Stage 5 fallback without constructing wave pipelines on
        // unsupported devices. Compare both searches on the same traversal.
        let gpu = &pipes.renderer.gpu;
        let available = gpu.0.features();
        let packed =
            available.contains(Features::SHADER_INT64 | Features::SHADER_INT64_ATOMIC_ALL_OPS);
        let mut runner = if packed && available.contains(Features::SUBGROUP) {
            eprintln!("contour_path,strategy-a");
            strategy_a(pipes, &tier, trial)
        } else {
            assert_eq!(mode, "search");
            if !packed {
                trial.traversal = Traversal::Split;
            }
            eprintln!("contour_path,portable,packed={packed}");
            let mut portable = Runner::new(&tier, pipes, trial);
            portable.configure_bins(pipes, selector::Mode::Portable);
            verify_scan(gpu, &portable.stream.live);
            portable
        };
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

// 8D.4a. Verify four phases once, then repeat the unchanged 8 px path
// in three A/A pairs. The CPU subdivision is only entered in the pilot.
#[test]
#[ignore = "Plan 25 supervised Standard tile costs"]
fn profile_tile_costs() {
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    assert!(std::env::var_os("RWR_TILE_COSTS").is_some());
    profile_with_device(device, |app, pipes| {
        let (tier, trial) = contour_workload();
        let mut runner = strategy_a(pipes, &tier, trial);
        runner.stream.live.select_contour(true);
        runner.run(app, pipes, &tier, trial, true);
        if std::env::var_os("RWR_FUSION_PILOT").is_none() {
            for _ in 0..6 {
                runner.run(app, pipes, &tier, trial, false);
            }
        }
    });
}

// 8D.4b. Timed pairs share a device but keep independent, correctly sized
// scans. Neither side pays for allocating or rebinding buffers mid-frame.
fn tile_pair() -> [RasterTiles; 2] {
    match std::env::var("RWR_TILE_PAIR").as_deref() {
        Ok("size") => [RasterTiles::Eight, RasterTiles::Four],
        Ok("lanes") => [RasterTiles::Four, RasterTiles::FourShort],
        Ok("local") => [RasterTiles::Eight, RasterTiles::Local],
        Ok("reuse") => [RasterTiles::Eight, RasterTiles::Reuse],
        _ => panic!("select size, lanes, local or reuse"),
    }
}

#[test]
#[ignore = "Plan 25 CPU-only preflight for both resident raster layouts"]
fn preflight_tile_pair() {
    let (mut tier, _) = contour_workload();
    let limits = wgpu::Limits {
        max_storage_buffer_binding_size: CEILING,
        max_buffer_size: CEILING,
        ..default()
    };
    for raster in tile_pair() {
        tier.raster = raster;
        tier.capacity(&limits);
    }
}

#[test]
#[ignore = "Plan 25 supervised global and local tile comparison"]
fn profile_tile_pair() {
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    assert!(std::env::var_os("RWR_TILE_COSTS").is_none());
    profile_with_device(device, |app, pipes| {
        let (mut tier, trial) = contour_workload();
        let layouts = tile_pair();
        let mut runners = layouts.map(|raster| {
            tier.raster = raster;
            let mut runner = strategy_a(pipes, &tier, trial);
            runner.stream.live.select_contour(true);
            verify_scan(&pipes.renderer.gpu, &runner.stream.live);
            runner
        });
        let mut orders = [[0, 1], [1, 0], [1, 0], [0, 1], [0, 1], [1, 0]];
        if std::env::var_os("RWR_TILE_REVERSE").is_some() {
            for order in &mut orders {
                order.reverse();
            }
        }
        compare(&orders, |path, pilot| {
            tier.raster = layouts[path];
            eprintln!("tile_strategy,{:?}", tier.raster);
            runners[path].run(app, pipes, &tier, trial, pilot);
        });
    });
}

// 8D.4d. Estimate from each posed centre in this view. Neither
// scatter order nor outline styling influences the decision.
fn width_flags(scene: &Scene) -> Vec<u32> {
    let camera = &scene.views[0].camera;
    scene
        .actors
        .iter()
        .enumerate()
        .map(|(i, actor)| {
            let width = actor.bounds.and_then(|bounds| {
                let centre = actor.world.transform_point(bounds.center.into());
                signals::width_px(camera, centre, scene.draws[i].widths)
            });
            u32::from(scene.visible.has(1, i) && width.is_some_and(|px| px >= 8.))
        })
        .collect()
}

impl Runner {
    pub(in super::super) fn prepare_tiles(
        &self,
        tier: &Tier,
        gpu: &RenderResources,
        scene: &Scene,
        step: usize,
        pilot: bool,
    ) {
        if tier.raster == RasterTiles::ByWidth {
            let flags = width_flags(scene);
            if pilot {
                eprintln!("width_flags,{step},{flags:?}");
            }
            gpu.1.write_buffer(
                self.split_flags.as_ref().unwrap(),
                0,
                bytemuck::cast_slice(&flags),
            );
        }
    }
}

fn adaptive_bytes(tier: &Tier) -> u64 {
    assert_eq!(tier.pages, 1);
    4 * tier.per_page() as u64
}

#[test]
#[ignore = "8D.4d CPU budget for one shared page and width flags"]
fn preflight_adaptive_tiles() {
    let (tier, _) = contour_workload();
    tier.capacity(&wgpu::Limits {
        max_storage_buffer_binding_size: CEILING,
        max_buffer_size: CEILING,
        ..default()
    });
    let bytes = adaptive_bytes(&tier);
    eprintln!("adaptive_bytes,{bytes},{bytes}");
}

#[test]
#[ignore = "8D.4d supervised fixed and adaptive tile comparison"]
fn profile_adaptive_tiles() {
    use scale::atlas::live::stream::offsets::PackedShade;
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    assert!(std::env::var_os("RWR_SAMPLE_WORK").is_some());
    profile_with_device(device, |app, pipes| {
        let (mut tier, trial) = contour_workload();
        let gpu = &pipes.renderer.gpu;
        let mut runner = strategy_a(pipes, &tier, trial);
        runner.stream.live.select_contour(true);
        verify_scan(gpu, &runner.stream.live);
        let bytes = adaptive_bytes(&tier);
        assert!(bytes <= gpu.0.limits().max_storage_buffer_binding_size);
        assert!(gpu.0.limits().max_storage_buffers_per_shader_stage >= 9);
        runner.split_flags = Some(writable(gpu, bytes));
        let layouts = [
            RasterTiles::Eight,
            RasterTiles::Local,
            RasterTiles::ByWidth,
            RasterTiles::ByLength,
        ];
        let shaders = layouts.map(|shape| {
            PackedShade::new(
                gpu,
                &runner.stream.live,
                &runner.scratch.records[0],
                shape,
                runner.split_flags.as_ref(),
            )
        });
        // Each choice occupies every position three times. All ordered
        // neighbours appear once per four blocks.
        let orders = std::array::from_fn::<_, 12, _>(|i| [0, 1, 3, 2].map(|j| (i + j) % 4));
        compare(&orders, |path, pilot| {
            tier.raster = layouts[path];
            shaders[path].select(&mut runner.stream.live);
            eprintln!("tile_strategy,{:?}", tier.raster);
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

// 8D.5. Keep the same page, scan, scatter and packed winner kernel.
// Only the post-scatter work and the input ID buffer vary.
#[test]
#[ignore = "8D.5 supervised depth ordering comparison"]
fn profile_depth_order() {
    compare_depth::<false>();
}

#[test]
#[ignore = "8D.6a supervised portable depth rejection comparison"]
fn profile_quadrant_rejection() {
    compare_depth::<true>();
}

fn compare_depth<const REJECT: bool>() {
    use scale::atlas::live::ordering::Variant;
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    profile_with_device(device, |app, pipes| {
        let (tier, trial) = contour_workload();
        assert!(tier.pages == 1 || (REJECT && tier.case.name == "cross-pages"));
        assert_eq!(tier.raster, RasterTiles::Eight);
        let gpu = &pipes.renderer.gpu;
        let mut runner = strategy_a(pipes, &tier, trial);
        let live = &mut runner.stream.live;
        live.select_contour(true);
        verify_scan(gpu, live);
        let scratch = writable(gpu, live.list_bytes());
        // Even 256 sample tests per reference must fit the pilot counters.
        let counters = REJECT.then(|| {
            assert!(u32::try_from(scratch.size() / 4 * 256).is_ok());
            writable(gpu, 16)
        });
        let variants = Variant::build(
            gpu,
            live,
            &runner.scratch.records[0],
            &scratch,
            counters.as_ref(),
        );
        let orders = std::array::from_fn::<_, 12, _>(|i| [0, 1, 3, 2].map(|j| (i + j) % 4));
        compare(&orders, |path, pilot| {
            variants[path].select(&mut runner.stream.live, pilot);
            eprintln!(
                "depth_strategy,{:?}{}",
                variants[path].order,
                if REJECT && path % 2 == 1 {
                    "Reject"
                } else {
                    ""
                }
            );
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

#[test]
#[ignore = "8D.6b supervised wave cooperation in packed shading"]
fn profile_shading_waves() {
    use scale::atlas::live::ordering::cooperation::{self, Trial as Path};
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    profile_with_device(device, |app, pipes| {
        let (tier, trial) = contour_workload();
        let gpu = &pipes.renderer.gpu;
        assert!(tier.pages == 1 || tier.case.name == "cross-pages");
        assert!(
            gpu.0.features().contains(Features::SUBGROUP),
            "wave experiment needs compute subgroups"
        );
        assert!(
            gpu.0
                .features()
                .contains(Features::SHADER_INT64 | Features::SHADER_INT64_ATOMIC_ALL_OPS),
            "packed winners unavailable"
        );
        let mut runner = strategy_a(pipes, &tier, trial);
        let live = &mut runner.stream.live;
        live.select_contour(true);
        verify_scan(gpu, live);
        let scratch = writable(gpu, live.list_bytes());
        let paths = cooperation::variants(gpu, live, &runner.scratch.records[0], &scratch);
        // Each path occupies each position once and follows every other path once.
        let orders =
            std::array::from_fn::<_, 8, _>(|i| [0, 1, 7, 2, 6, 3, 5, 4].map(|j| (i + j) % 8));
        compare(&orders, |path, pilot| {
            paths[path].select(&mut runner.stream.live, pilot);
            eprintln!("depth_strategy,{:?}", Path::ALL[path]);
            runner.run(app, pipes, &tier, trial, pilot);
        });
    });
}

#[test]
#[ignore = "8D review of block-base reads in packed shading"]
fn profile_base_reads() {
    use scale::atlas::live::stream::offsets::BaseReads;
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    if std::env::var_os("RWR_DUMP_HLSL").is_some() {
        assert!(std::env::var_os("RWR_FUSION_PILOT").is_some());
        App::new().add_plugins(bevy::log::LogPlugin {
            filter: "wgpu_hal::dx12::device=debug".into(),
            ..default()
        });
    }
    profile_with_device(device, |app, pipes| {
        let (tier, trial) = contour_workload();
        assert_eq!(tier.pages, 1);
        assert!(matches!(trial.traversal, Traversal::Packed));
        let (mut runner, passes) = setup_for(pipes, &tier, trial);
        let gpu = &pipes.renderer.gpu;
        runner.stream.live.select_contour(true);
        let variants = if std::env::var_os("RWR_CHECK_EMPTY").is_some() {
            eprintln!("offset_controls,skip_empty");
            BaseReads::skip_empty(gpu, &runner.stream.live, &runner.scratch.records[0])
        } else {
            BaseReads::new(gpu, &runner.stream.live, &runner.scratch.records[0])
        };
        runner.bins = Some(selector::Bins::fused(passes));
        runner.fused = true;
        let rotate = usize::from(std::env::var_os("RWR_ROTATE_OFFSETS").is_some());
        let orders = std::array::from_fn::<_, 8, _>(|i| [0, 1, 3, 2].map(|j| (i + j + rotate) % 4));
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

// 8D review. Match 8C's A/A then A/B, B/A, A/B order. Both paths
// compute posed bounds for the directory. Only the frustum test changes.
#[test]
#[ignore = "8D supervised retained Standard scale review"]
fn profile_retained_scale() {
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    profile_with_device(device, |app, pipes| {
        let (tier, mut trial) = contour_workload();
        assert!(matches!(tier.review, Review::Scale));
        assert_eq!(trial.style, Style::Standard);
        assert!(matches!(trial.traversal, Traversal::Packed));
        let mut runner = strategy_a(pipes, &tier, trial);
        let pilot = std::env::var_os("RWR_FUSION_PILOT").is_some();
        if pilot {
            verify_scan(&pipes.renderer.gpu, &runner.stream.live);
            // Compare nearest-first contours with the established full
            // neighbourhood on the same allocation, outside the timings.
            runner.stream.live.select_contour(false);
            eprintln!("review_path,reference");
            runner.run(app, pipes, &tier, trial, true);
        }
        runner.stream.live.select_contour(true);
        let order = if pilot { "PA" } else { "PPPPPPPAAPPA" };
        for mode in order.chars() {
            trial.cull = mode == 'P';
            eprintln!("review_path,{mode}");
            runner.run(app, pipes, &tier, trial, pilot);
        }
    });
}

// Same resident renderer and posed selection throughout. S/S measures noise,
// then S/P, P/S, S/P compare serial sampling with the live-guide candidate.
#[test]
#[ignore = "Plan 18 supervised CPU pose comparison on the retained 8D renderer"]
fn profile_pose_scale() {
    use crate::animation::parallel::{Workers, trial};
    assert_eq!(
        std::env::var("RWR_CONTOUR_COMPARE").as_deref(),
        Ok("search")
    );
    profile_with_device(device, |app, pipes| {
        let batch = trial().unwrap();
        assert!(batch > 0);
        let (tier, mut trial) = contour_workload();
        assert!(matches!(tier.review, Review::Scale));
        assert_eq!(trial.style, Style::Standard);
        assert!(matches!(trial.traversal, Traversal::Packed));
        trial.cull = true;
        let mut runner = strategy_a(pipes, &tier, trial);
        runner.stream.live.select_contour(true);
        let pilot = std::env::var_os("RWR_FUSION_PILOT").is_some();
        let order = if pilot { "SLP" } else { "SSSSSSSPPSSP" };
        for path in order.chars() {
            eprintln!("pose_path,{path}");
            let mut workers = Workers::default();
            workers.batch = batch;
            if path == 'P' {
                workers.pool = Some(crate::rotation::GuidePool::new(true));
            }
            runner.run_with_poses(
                app,
                pipes,
                &tier,
                trial,
                pilot,
                (path != 'S').then_some(&mut workers),
            );
            if path != 'S' {
                let (active, rows, _, _) = workers.stats();
                assert_eq!(rows, tier.case.fixture.jobs.len());
                let (builds, guides, bytes) = workers.guide_stats();
                eprintln!("pose_workers,{active},{builds},{guides},{bytes}");
            }
        }
    });
}

fn device() -> RenderResources {
    let waves = Features::SUBGROUP | Features::SUBGROUP_BARRIER | Features::SUBGROUP_VERTEX;
    let disabled = match std::env::var("RWR_STRATEGY_DISABLE").as_deref() {
        Err(std::env::VarError::NotPresent) => Features::empty(),
        Ok("waves") => waves,
        Ok(mode @ ("packed" | "all")) => {
            let packed = Features::SHADER_INT64
                | Features::TEXTURE_INT64_ATOMIC
                | Features::SHADER_INT64_ATOMIC_ALL_OPS
                | Features::SHADER_INT64_ATOMIC_MIN_MAX;
            if mode == "all" {
                packed | waves
            } else {
                packed
            }
        }
        _ => panic!("expected waves, packed or all"),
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
