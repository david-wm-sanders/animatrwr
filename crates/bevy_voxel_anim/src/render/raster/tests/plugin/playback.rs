//! Plan 25 H.1. One serial Ultra host per supervised run. Rewind the
//! players before repeating the workload with per-actor instrumentation.
mod batches;
mod parity;
use super::{activate, demand, qualification, running_cowboy, selected};
use crate::{
    PoseEvaluationPolicy, PoseSampler, RotationMethod, RotationSettings, VoxelRasterBudget,
    animation::{parallel::contiguous::Contiguous, profile as meter},
    components::{AnimationPlayer, ClipTransition, SkeletonData},
    render::{
        raster::Views,
        test_support::{
            camera::render_id,
            scale::{Geometry, Shape, Workload},
        },
    },
    spawn_voxel_character_with_playback,
};
use bevy::{
    prelude::*,
    render::{Render, RenderApp, RenderSystems},
    time::TimeUpdateStrategy,
};
use bevy_rwr_assets::{VoxelAnimationAsset, parse_animation_asset};
use gpu_benchmark::{completed, serial_wait, supervision};
use std::{
    sync::atomic::Ordering::Relaxed,
    time::{Duration, Instant},
};

#[derive(Resource)]
struct Prepared(Instant);

fn install(app: &mut App) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 60.,
    )));
    let render = app.sub_app_mut(RenderApp);
    let mut extract = render.take_extract().unwrap();
    render.set_extract(move |main, world| {
        let _timer = meter::EXTRACT.start();
        extract(main, world);
    });
    render
        .insert_resource(Prepared(Instant::now()))
        .add_systems(
            Render,
            (|mut t: ResMut<Prepared>| t.0 = Instant::now())
                .after(RenderSystems::Prepare)
                .before(RenderSystems::Render),
        );
}

struct Scene {
    camera: Entity,
    count: u16,
    end: f32,
    reversal: (String, f32),
}

fn reversal(library: &VoxelAnimationAsset) -> (String, f32) {
    let (cowboy, _) = running_cowboy();
    let mut pose = SkeletonData::default();
    for (id, clip) in library.clips.iter().enumerate() {
        for key in &clip.keyframes {
            let mut sampler = PoseSampler::default();
            sampler.sample_paused_pose(&mut pose, &cowboy, clip, key.time);
            if sampler.builds > 0 {
                return (id.to_string(), key.time);
            }
        }
    }
    panic!("expected a local transport reversal")
}

fn roster(app: &mut App, camera: Entity, count: u16) -> Scene {
    let path = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
        .join("media/packages/vanilla/models/soldier_animations.xml");
    let library = parse_animation_asset(&std::fs::read_to_string(path).unwrap()).unwrap();
    let end = library.clips[library.name_to_index["running"]].end_time;
    let reversal = reversal(&library);
    let library = app.world_mut().resource_mut::<Assets<_>>().add(library);
    let models: Vec<_> = demand::models()
        .map(|model| {
            let n = model.points.len();
            (app.world_mut().resource_mut::<Assets<_>>().add(model), n)
        })
        .collect();
    assert_eq!(
        (models.len(), models.iter().map(|m| m.1).sum::<usize>()),
        (274, 577_013)
    );
    let edge = (count - 1).isqrt() + 1;
    let centre = f32::from(edge - 1) * 0.5;
    let mut commands = app.world_mut().commands();
    let mut points = 0;
    for i in 0..count {
        let (model, n) = &models[usize::from(i) % models.len()];
        points += n;
        let pos = Vec3::new(
            f32::from(i % edge) - centre,
            0.,
            f32::from(i / edge) - centre,
        );
        spawn_voxel_character_with_playback(
            &mut commands,
            model.clone(),
            library.clone(),
            Transform::from_translation(pos * 65.),
            AnimationPlayer {
                clip_name: "running".into(),
                time: 0.,
                speed: 1.,
                playing: false,
            },
        );
    }
    app.world_mut().flush();
    demand::grid_camera(app, camera, f32::from(edge) / 17.);
    eprintln!("roster,{count},{points},{reversal:?}");
    Scene {
        camera,
        count,
        end,
        reversal,
    }
}

impl Scene {
    fn reset(&self, app: &mut App, phase: &str) {
        let world = app.world_mut();
        let mut query = world.query::<(&mut AnimationPlayer, &mut ClipTransition)>();
        assert_eq!(query.iter(world).len(), usize::from(self.count));
        for (index, (mut player, mut transition)) in query.iter_mut(world).enumerate() {
            let i = u16::try_from(index).unwrap();
            let shared = phase == "sync";
            transition.outgoing = None;
            player.play_clip(&mut transition, "running", 0.);
            player.time = if shared {
                0.
            } else {
                f32::from(i) / f32::from(self.count) * self.end
            };
            player.speed = if shared {
                1.
            } else {
                0.75 + f32::from(i % 11) * 0.05
            };
            player.playing = match phase {
                "pause" => false,
                "mixed" => i.is_multiple_of(2),
                "sparse" => i.is_multiple_of(256),
                _ => true,
            };
            if phase == "blend" {
                player.play_clip(&mut transition, "walking", 1.);
            } else if phase == "cold" {
                player.play_clip(&mut transition, &self.reversal.0, 0.);
                player.time = self.reversal.1;
                player.playing = false;
            }
        }
    }

    // Check the raw and outlined samples outside timing. Only the root
    // transform changes. The player and the camera stay still.
    fn move_paused(&self, app: &mut App) {
        self.reset(app, "pause");
        for _ in 0..12 {
            app.update();
        }
        let world = app.world_mut();
        let (actor, &original) = world
            .query_filtered::<(Entity, &Transform), With<AnimationPlayer>>()
            .iter(world)
            .nth(usize::from(self.count / 2))
            .unwrap();
        let sample =
            |app: &mut App, name| super::recovery::frame(app, self.camera, name)[0].samples;
        let before = sample(app, "paused");
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .x += 24.;
        let moved = sample(app, "moved");
        assert_ne!(before, moved);
        *app.world_mut().get_mut::<Transform>(actor).unwrap() = original;
        assert_eq!(before, sample(app, "restored"));
        eprintln!("movement,{before},{moved}");
    }

    fn visible(&self, app: &App) -> u32 {
        assert!(selected(app, self.camera));
        let views = app.sub_app(RenderApp).world().resource::<Views>();
        let layers = views.active(render_id(app, self.camera)).unwrap();
        let [pass] = &layers.passes[..] else {
            panic!("expected one opaque pass")
        };
        let layout = pass.reservation.layout;
        assert!(layout.regional_bins > 0);
        assert!(pass.feedback.as_ref().unwrap().selector.is_none());
        assert_eq!(pass.composed.load(Relaxed), layout.actors);
        layout.actors
    }

    fn sample(&self, app: &mut App, phase: &str, step: u32, detail: bool) {
        let before = completed(app);
        let start = Instant::now();
        app.update();
        let wall = start.elapsed().as_nanos();
        let prep = (app.sub_app(RenderApp).world().resource::<Prepared>().0 - start).as_nanos();
        let wait = serial_wait(app).as_nanos();
        assert_eq!(completed(app), before + 1);
        let visible = self.visible(app);
        if matches!(phase, "partial" | "fringe") {
            assert!(visible > 0 && visible < u32::from(self.count));
        } else {
            assert_eq!(visible, u32::from(self.count));
        }
        let [
            play,
            bones,
            guides,
            bounds,
            upload,
            clock,
            adapt,
            extract,
            writes,
            builds,
            rebuilds,
            compares,
            selection,
            advanced,
            deferred,
            reused,
            misses,
        ] = drain();
        let mode = app.world().get_resource::<Contiguous>();
        let fused = matches!(mode, Some(Contiguous::Fused));
        assert_eq!([play.1, bounds.1, extract.1], [1; 3]);
        assert_eq!(upload.1, u64::from(!fused));
        if mode.is_some() {
            let (gather, _) = meter::GATHER.take();
            let (commit, _) = meter::COMMIT.take();
            eprintln!("batch,{gather},{commit}");
        }
        if detail {
            assert_eq!(bones.1 + deferred.1 + reused.1, u64::from(self.count));
            if matches!(phase, "pause" | "warm") {
                assert_eq!((bones.1, guides.1, writes.1), (0, 0, 0));
            } else if phase == "mixed" {
                assert_eq!(bones.1, u64::from(self.count / 2));
            } else if phase == "ramp" {
                assert!(writes.1 <= bones.1);
            } else if phase == "sparse" {
                assert_eq!(bones.1, u64::from(self.count.div_ceil(256)));
            } else {
                assert_eq!(bones.1 + deferred.1, u64::from(self.count));
            }
            if phase == "cold" {
                assert!(builds.1 > 0);
            }
        }
        if detail && let Some(filter) = app.world().get_resource::<crate::poses::staging::Filter>()
        {
            if phase == "pause" {
                assert_eq!(compares.1, 0);
            } else if *filter == crate::poses::staging::Filter::Mask {
                assert_eq!(compares.1, bones.1);
            }
        }
        // Stable roster with contiguous slots. One write dirties the full
        // initialised prefix, irrespective of spare capacity in the buffer.
        let bytes = if writes.1 == 0 {
            0
        } else {
            usize::from(self.count) * size_of::<crate::poses::Pose>()
        };
        eprintln!(
            "pose,{phase},{step},{detail},{visible},{wall},{prep},{wait},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{bytes},{},{},{},{},{}",
            play.0,
            bones.0,
            guides.0,
            bounds.0,
            upload.0,
            clock.0,
            adapt.0,
            extract.0,
            bones.1,
            guides.1,
            writes.1,
            builds.1,
            rebuilds.1,
            compares.1,
            selection.0,
            advanced.1,
            deferred.1,
            reused.1,
            misses.1
        );
    }

    fn series(&self, app: &mut App, phase: &str) {
        for detail in [false, true] {
            meter::DETAIL.store(detail, Relaxed);
            if phase != "fixture" {
                self.reset(app, phase);
            }
            for _ in 0..12 {
                app.update();
            }
            let [.., (build_ns, misses)] = drain();
            if misses > 0 {
                eprintln!("misses,{phase},{misses},{build_ns}");
            }
            for step in 0..48 {
                self.sample(app, phase, step, detail);
            }
        }
    }

    fn switches(&self, app: &mut App) {
        // Changing method clears the real sampler cache. Exclude the setup
        // update and clip assignment, then compare the first two evaluations.
        meter::DETAIL.store(true, Relaxed);
        for step in 0..12 {
            self.reset(app, "sync");
            app.world_mut().resource_mut::<RotationSettings>().method = RotationMethod::ShortestArc;
            app.update();
            drain();
            app.world_mut().resource_mut::<RotationSettings>().method =
                RotationMethod::LocalTransport;
            self.reset(app, "cold");
            self.sample(app, "cold", step, true);
            self.sample(app, "warm", step, true);
        }
    }
}

fn drain() -> [(u64, u64); 17] {
    use meter::{
        ADAPT, BONES, BOUNDS, BUILDS, CLOCK_OVERRIDE, EXTRACT, GUIDES, PLAYBACK, UPLOAD, WRITES,
    };
    [
        &PLAYBACK,
        &BONES,
        &GUIDES,
        &BOUNDS,
        &UPLOAD,
        &CLOCK_OVERRIDE,
        &ADAPT,
        &EXTRACT,
        &WRITES,
        &BUILDS,
        &meter::REBUILDS,
        &meter::COMPARES,
        &meter::SELECT,
        &meter::ADVANCED,
        &meter::DEFERRED,
        &meter::REUSED,
        &meter::MISSES,
    ]
    .map(meter::Meter::take)
}

#[test]
#[ignore = "Supervised Ultra serial playback with installed vanilla assets"]
fn serial() {
    let case = std::env::var("RWR_POSE_CASE").unwrap();
    let (mut app, camera) = demand::host();
    app.insert_resource(VoxelRasterBudget(3 << 30));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .capacity_override = None;
    install(&mut app);
    supervision::admit(&mut app, "actors").unwrap();
    let fixture = matches!(case.as_str(), "many" | "dense");
    let scene = if fixture {
        let shape = if case == "many" {
            Shape::Many
        } else {
            Shape::Dense
        };
        let w = Workload::new(10_000_000, shape, Geometry::Shared).unwrap();
        qualification::spawn(&mut app, camera, shape, &w, 2.8);
        Scene {
            camera,
            count: u16::try_from(w.actors).unwrap(),
            end: 0.,
            reversal: (String::new(), 0.),
        }
    } else {
        roster(&mut app, camera, case.parse().unwrap())
    };
    activate(&mut app, camera);
    if !fixture && matches!(scene.count, 274 | 512 | 1024) {
        scene.move_paused(&mut app);
    }
    eprintln!(
        "workers,{}",
        bevy::tasks::ComputeTaskPool::get().thread_num()
    );
    supervision::admit_timing(&mut app, "poses").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    meter::ENABLED.store(true, Relaxed);
    if fixture {
        scene.series(&mut app, "fixture");
    } else if std::env::var_os("RWR_POSE_PAIRS").is_some() {
        // Same entity order for every rewind. Change a policy value in
        // place so the archetype and playback query order stay identical.
        let world = app.world_mut();
        let roots = world
            .query_filtered::<Entity, With<AnimationPlayer>>()
            .iter(world)
            .collect::<Vec<_>>();
        for root in roots {
            world.entity_mut(root).insert(PoseEvaluationPolicy::Always);
        }
        for run in ["A0", "A1", "A2", "B2", "B3", "A3", "A4", "B4", "B5", "A5"] {
            eprintln!("run,{run}");
            let world = app.world_mut();
            for mut policy in world.query::<&mut PoseEvaluationPolicy>().iter_mut(world) {
                *policy = if run.starts_with('A') {
                    PoseEvaluationPolicy::Always
                } else {
                    PoseEvaluationPolicy::WhenVisible
                };
            }
            scene.matrix(&mut app, true);
        }
    } else {
        scene.matrix(&mut app, false);
    }
    meter::DETAIL.store(false, Relaxed);
    meter::ENABLED.store(false, Relaxed);
    supervision::boundary(&mut app, "after").unwrap();
}

impl Scene {
    fn matrix(&self, app: &mut App, paired: bool) {
        let scale = f32::from((self.count - 1).isqrt() + 1) / 17.;
        demand::grid_camera(app, self.camera, scale);
        self.series(app, "sync");
        self.series(app, "independent");
        if matches!(self.count, 274 | 512 | 1024) {
            self.series(app, "pause");
            self.series(app, "mixed");
            self.series(app, "blend");
            self.switches(app);
            demand::grid_camera(app, self.camera, 0.3 * scale);
            self.series(app, "partial");
            if paired {
                demand::grid_camera(app, self.camera, 0.18 * scale);
                app.world_mut()
                    .get_mut::<Transform>(self.camera)
                    .unwrap()
                    .translation += Vec3::new(430., 0., -430.) * scale;
                self.series(app, "fringe");
            }
        }
    }
}
