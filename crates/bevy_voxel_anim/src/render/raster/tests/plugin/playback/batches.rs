//! Supervised H.2. One threaded binary, one camera and one roster for all arms.
use super::{Scene, activate, demand, drain, install, meter, roster};
use crate::{
    PoseEvaluationPolicy, VoxelAnimSet, VoxelRasterBudget,
    animation::{
        culling,
        parallel::{
            self, StageRows, WorkerBounds, Workers,
            contiguous::{self, Contiguous},
        },
    },
    bounds::{self, PosedCenters},
    components::AnimationPlayer,
    poses,
    render::raster::Views,
    rotation::GuidePool,
};
use bevy::{camera::visibility::VisibilitySystems, prelude::*, render::RenderApp};
use gpu_benchmark::supervision;
use std::sync::atomic::Ordering::Relaxed;

pub(super) fn variants() -> Vec<String> {
    let Ok(variants) = std::env::var("RWR_POSE_VARIANTS") else {
        return vec!["serial".into()];
    };
    assert_eq!(parallel::trial(), Some(parallel::PLAYBACK_BATCH_SIZE));
    variants.split(',').map(str::to_owned).collect()
}

pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            parallel::animate_parallel
                .in_set(VoxelAnimSet::Animate)
                .after(culling::select)
                .run_if(resource_exists::<Workers>)
                .run_if(not(resource_exists::<Contiguous>)),
            contiguous::animate
                .in_set(VoxelAnimSet::Animate)
                .after(culling::select)
                .run_if(resource_exists::<Contiguous>),
            (|| poses::staging::STAGING_ROWS)
                .pipe(poses::staging::upload_ranges)
                .in_set(VoxelAnimSet::UploadMaterials)
                .run_if(resource_exists::<StageRows>)
                .run_if(not(resource_exists::<Contiguous>)),
        ),
    )
    .add_systems(
        PostUpdate,
        bounds::apply_centers
            .after(TransformSystems::Propagate)
            .before(VisibilitySystems::CheckVisibility)
            .run_if(resource_exists::<WorkerBounds>),
    );
}

// Split and fused both include worker bounds. Only split stages in a second pass.
pub(super) fn configure(world: &mut World, variant: &str) {
    let (batch, extra) = variant.split_once('+').unwrap_or((variant, ""));
    world.resource_mut::<culling::ClipBounds>().worker_batch = (extra == "select").then_some(16);
    world.remove_resource::<Workers>();
    world.remove_resource::<StageRows>();
    world.remove_resource::<Contiguous>();
    world.remove_resource::<poses::staging::Filter>();
    let had_centers = world.remove_resource::<WorkerBounds>().is_some();
    world.remove_resource::<parallel::Demand>();
    let extra = if let Some(range) = extra.strip_prefix("demand") {
        let (enter, leave) = range.split_once('-').unwrap();
        world.insert_resource(parallel::Demand::new(
            enter.parse().unwrap(),
            leave.parse().unwrap(),
        ));
        "mask"
    } else {
        extra
    };
    let split = matches!(extra, "split" | "guard" | "mask");
    let centers = split || matches!(extra, "bounds" | "fused");
    if had_centers != centers {
        let roots: Vec<_> = world
            .query_filtered::<Entity, With<AnimationPlayer>>()
            .iter(world)
            .collect();
        for id in roots {
            if had_centers {
                world.entity_mut(id).remove::<PosedCenters>();
            } else {
                world.entity_mut(id).insert(PosedCenters::default());
            }
        }
    }
    if centers {
        world.insert_resource(WorkerBounds);
    }
    if split || matches!(extra, "rows" | "fused") {
        world.insert_resource(StageRows);
    }
    match extra {
        "gather" => world.insert_resource(Contiguous::Gather),
        "fused" => world.insert_resource(Contiguous::Fused),
        "guard" => world.insert_resource(poses::staging::Filter::Guard),
        "mask" => world.insert_resource(poses::staging::Filter::Mask),
        "" | "guides" | "select" | "bounds" | "rows" | "split" => {}
        _ => panic!("unknown trial {variant}"),
    }
    if batch != "serial" {
        world.init_resource::<Workers>();
        let mut workers = world.resource_mut::<Workers>();
        workers.batch = if batch == "auto" {
            0
        } else {
            batch.parse().unwrap()
        };
        if extra == "guides" {
            workers.pool = Some(GuidePool::new(true));
        }
    }
}

// Steady roster, rising and falling demand. A newly paused actor needs
// one last evaluation. Record the actual number rather than assuming it.
fn ramp(scene: &Scene, app: &mut App) {
    const COUNTS: [usize; 16] = [
        0, 256, 384, 448, 512, 480, 544, 640, 768, 1024, 768, 640, 512, 448, 320, 0,
    ];
    assert_eq!(scene.count, 1024);
    for detail in [false, true] {
        meter::DETAIL.store(detail, Relaxed);
        scene.reset(app, "pause");
        for _ in 0..12 {
            app.update();
        }
        drain();
        for (i, n) in COUNTS.into_iter().enumerate() {
            let world = app.world_mut();
            for (j, mut player) in world
                .query::<&mut AnimationPlayer>()
                .iter_mut(world)
                .enumerate()
            {
                if player.playing != (j < n) {
                    player.playing = j < n;
                }
            }
            for frame in 0..4 {
                let step = u32::try_from(i * 4 + frame).unwrap();
                scene.sample(app, "ramp", step, detail);
                if let Some(demand) = app.world().get_resource::<parallel::Demand>() {
                    let expected = if frame == 0 && i > 0 {
                        n.max(COUNTS[i - 1])
                    } else {
                        n
                    };
                    assert_eq!(demand.changed, expected);
                    eprintln!(
                        "demand,{step},{detail},{n},{},{}",
                        demand.changed, demand.parallel
                    );
                }
            }
        }
    }
}

fn sample_phase(scene: &Scene, app: &mut App, phase: &str, steps: u32) {
    let scale = f32::from((scene.count - 1).isqrt() + 1) / 17.;
    let distance = match phase {
        "partial" => 0.3,
        "fringe" => 0.18,
        _ => 1.,
    };
    demand::grid_camera(app, scene.camera, distance * scale);
    if phase == "fringe" {
        app.world_mut()
            .get_mut::<Transform>(scene.camera)
            .unwrap()
            .translation += Vec3::new(430., 0., -430.) * scale;
    }
    if phase == "ramp" {
        ramp(scene, app);
        return;
    }
    if phase == "switch" {
        scene.switches(app);
        return;
    }
    assert!(matches!(
        phase,
        "sync" | "independent" | "pause" | "mixed" | "blend" | "partial" | "fringe" | "sparse"
    ));
    // Replay the first four measured steps with counters in a separate pass.
    for detail in [false, true] {
        meter::DETAIL.store(detail, Relaxed);
        scene.reset(app, phase);
        for _ in 0..12 {
            app.update();
        }
        drain();
        meter::GATHER.take();
        meter::COMMIT.take();
        for step in 0..if detail { 4 } else { steps } {
            scene.sample(app, phase, step, detail);
        }
        if let Some(mut workers) = app.world_mut().get_resource_mut::<Workers>() {
            let (active, rows, _, _) = workers.stats();
            assert_eq!(rows, usize::from(scene.count));
            eprintln!("active,{phase},{detail},{active}");
        }
    }
}

#[test]
#[ignore = "Supervised threaded Ultra H.2 playback matrix with installed vanilla assets"]
fn compare() {
    let variants = variants();
    let (mut app, camera) = demand::host();
    register(&mut app);
    measure(app, camera, &variants, true);
}

// Public executors are fixed at startup. Pair fresh processes externally and
// repeat each workload in reverse policy order to limit ordering effects.
#[test]
#[ignore = "Supervised Ultra H.6E public serial playback"]
fn public_serial() {
    public_playback(crate::VoxelPlaybackExecution::Serial, "serial");
}

#[cfg(feature = "parallel-playback")]
#[test]
#[ignore = "Supervised Ultra H.6E public parallel playback"]
fn public_parallel() {
    public_playback(crate::VoxelPlaybackExecution::Parallel, "parallel");
}

fn public_playback(execution: crate::VoxelPlaybackExecution, label: &str) {
    assert_eq!(parallel::trial(), Some(parallel::PLAYBACK_BATCH_SIZE));
    let (app, camera) = demand::host_with_playback(execution);
    let status = app.world().resource::<crate::VoxelPlaybackStatus>();
    assert_eq!(status.effective, execution);
    assert_eq!(status.fallback, None);
    measure(app, camera, &[label.to_owned(), label.to_owned()], false);
}

fn measure(mut app: App, camera: Entity, variants: &[String], trial: bool) {
    let count = std::env::var("RWR_POSE_CASE").unwrap().parse().unwrap();
    let phases = std::env::var("RWR_POSE_PHASES").unwrap();
    let steps = std::env::var("RWR_POSE_STEPS").unwrap().parse().unwrap();
    assert!((1..=48).contains(&steps));
    app.insert_resource(VoxelRasterBudget(3 << 30));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .capacity_override = None;
    install(&mut app);
    supervision::admit(&mut app, "actors").unwrap();
    let scene = roster(&mut app, camera, count);
    activate(&mut app, camera);
    let world = app.world_mut();
    let roots = world
        .query_filtered::<Entity, With<AnimationPlayer>>()
        .iter(world)
        .collect::<Vec<_>>();
    world.insert_batch(
        roots
            .into_iter()
            .map(|root| (root, PoseEvaluationPolicy::Always)),
    );
    eprintln!(
        "workers,{}",
        bevy::tasks::ComputeTaskPool::get().thread_num()
    );
    supervision::admit_timing(&mut app, "workers").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    meter::ENABLED.store(true, Relaxed);
    for (i, variant) in variants.iter().enumerate() {
        if trial {
            configure(app.world_mut(), variant);
        }
        let mut policies = [
            PoseEvaluationPolicy::Always,
            PoseEvaluationPolicy::WhenVisible,
        ];
        if i % 2 != 0 {
            policies.reverse();
        }
        for policy in policies {
            eprintln!("run,{i},{variant},{policy:?}");
            let world = app.world_mut();
            for mut current in world.query::<&mut PoseEvaluationPolicy>().iter_mut(world) {
                *current = policy;
            }
            for phase in phases.split(',') {
                sample_phase(&scene, &mut app, phase, steps);
            }
        }
    }
    meter::DETAIL.store(false, Relaxed);
    meter::ENABLED.store(false, Relaxed);
    supervision::boundary(&mut app, "after").unwrap();
}
