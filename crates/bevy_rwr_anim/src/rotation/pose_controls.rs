//! CPU-only serial and parallel pose controls. Run alone in a fresh process so the task pools
//! and the transport cache have a known starting state.
mod bounds_trial;

use super::PoseSampler;
use crate::animation::parallel::{Workers, animate_parallel, trial};
use crate::{
    BoneBounds, SkinnedUniforms, VoxelRenderSettings, animation::animate_skeletons,
    bounds::update_bounds, components::SkinnedBillboard, poses, prelude::*,
};
use bevy::{
    prelude::*,
    render::storage::ShaderBuffer,
    tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool},
};
use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
use std::{
    fs,
    hint::black_box,
    path::PathBuf,
    time::{Duration, Instant},
};

const LOOPS: [&str; 8] = [
    "walking",
    "running",
    "walking backwards",
    "crouching forwards",
    "crouching backwards",
    "climbing ladder",
    "swimming still",
    "swimming forwards",
];

pub(crate) struct Roster {
    pub(crate) models: Vec<VoxelModelAsset>,
    pub(crate) library: VoxelAnimationAsset,
    cowboy: usize,
}

impl Roster {
    pub(crate) fn load() -> Self {
        let root = PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
            .join("media/packages/vanilla/models");
        let library = parse_animation_asset(
            &fs::read_to_string(root.join("soldier_animations.xml")).unwrap(),
        )
        .unwrap();
        // Input is the sorted, checked vanilla roster supplied by the host.
        // Keep Steam and catalogue dependencies out of the plugin.
        let paths = fs::read_to_string(std::env::var_os("RWR_POSE_ROSTER").unwrap()).unwrap();
        let cowboy = paths
            .lines()
            .position(|p| p == "soldier_cowboy_pink.xml")
            .unwrap();
        let models: Vec<_> = paths
            .lines()
            .map(|p| {
                let model = parse_voxel_model(&fs::read_to_string(root.join(p)).unwrap()).unwrap();
                assert_eq!(model.particle_count, 15);
                model
            })
            .collect();
        assert!(models.len() >= 266);
        Self {
            models,
            library,
            cowboy,
        }
    }

    fn player(&self, i: u16, count: u16, independent: bool) -> AnimationPlayer {
        let name = if independent {
            LOOPS[usize::from(i) % LOOPS.len()]
        } else {
            "running"
        };
        let clip = &self.library.clips[self.library.name_to_index[name]];
        assert!(clip.looped && clip.end_time > 0.);
        AnimationPlayer {
            clip_name: name.into(),
            time: if independent {
                f32::from(i) / f32::from(count) * clip.end_time
            } else {
                0.
            },
            speed: if independent {
                0.75 + f32::from(i % 11) * 0.05
            } else {
                1.
            },
            playing: true,
        }
    }

    fn scene(&self, count: u16, independent: bool) -> World {
        let mut world = World::new();
        let mut models = Assets::default();
        let mut animations = Assets::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut table = poses::PoseTable::default();
        let library = animations.add(self.library.clone());
        let rigs: Vec<_> = self
            .models
            .iter()
            .map(|m| (models.add(m.clone()), BoneBounds::new(&m.points)))
            .collect();
        for i in 0..count {
            let n = usize::from(i);
            let (model, bounds) = &rigs[if count == 1 {
                self.cowboy
            } else {
                n % rigs.len()
            }];
            let player = self.player(i, count, independent);
            let (slot, _) = table.allocate(&mut buffers).unwrap();
            let skeleton = world
                .spawn((
                    SkeletonData::default(),
                    player,
                    ClipTransition::default(),
                    AnimationSet(library.clone()),
                    VoxelModelRef(model.clone()),
                    bounds.clone(),
                    slot,
                ))
                .id();
            world.spawn((
                ChildOf(skeleton),
                SkinnedBillboard {
                    skeleton,
                    model: model.clone(),
                },
                GlobalTransform::IDENTITY,
                SkinnedUniforms::default(),
            ));
        }
        world.insert_resource(models);
        world.insert_resource(animations);
        world.insert_resource(buffers);
        world.insert_resource(table);
        world.init_resource::<Messages<AnimationFinished>>();
        world.init_resource::<VoxelRenderSettings>();
        world.init_resource::<Time>();
        world
    }

    // Find a real reversal once. Compare the same pose with an empty and a
    // populated guide cache, reusing already allocated particle storage.
    fn measure_guides(&self) {
        let model = &self.models[self.cowboy];
        let mut pose = SkeletonData::default();
        for (id, clip) in self.library.clips.iter().enumerate() {
            for frame in &clip.keyframes {
                let mut probe = PoseSampler::default();
                probe.sample_paused_pose(&mut pose, model, clip, frame.time);
                if probe.guides.is_empty() {
                    continue;
                }
                for _ in 0..32 {
                    let mut sampler = PoseSampler::default();
                    let start = Instant::now();
                    sampler.sample_paused_pose(&mut pose, model, clip, frame.time);
                    let cold = start.elapsed().as_nanos();
                    black_box(&pose);
                    let start = Instant::now();
                    for _ in 0..32 {
                        sampler.sample_paused_pose(&mut pose, model, clip, frame.time);
                        black_box(&pose);
                    }
                    let warm = start.elapsed().as_nanos() / 32;
                    eprintln!(
                        "guides,{id},{},{},{cold},{warm}",
                        frame.time,
                        sampler.guides.len()
                    );
                }
                return;
            }
        }
        panic!("no local transport guide exercised");
    }
}

#[test]
#[ignore = "Plan 18 serial controls with installed vanilla models and RWR_POSE_ROSTER"]
fn profile_serial_poses() {
    App::new().add_plugins(bevy::app::TaskPoolPlugin::default());
    eprintln!(
        "pools,{},{},{}",
        ComputeTaskPool::get().thread_num(),
        AsyncComputeTaskPool::get().thread_num(),
        IoTaskPool::get().thread_num()
    );
    let roster = Roster::load();
    roster.measure_guides();
    profile_queries(&roster, None, false);
}

#[test]
#[ignore = "Plan 18 CPU pose batches. Set RWR_POSE_WORKERS and RWR_POSE_BATCH"]
fn profile_pose_queries() {
    let batch = trial();
    let roster = Roster::load();
    profile_queries(&roster, batch, true);
    completion_burst(&roster, batch);
}

fn evaluate(world: &mut World, parallel: bool) {
    if parallel {
        world.run_system_cached(animate_parallel).unwrap();
    } else {
        world.run_system_cached(animate_skeletons).unwrap();
    }
}

// End one quarter of a mixed population together. Setup and consumer
// assertions are outside the clock, event construction and publication inside.
fn completion_burst(roster: &Roster, batch: Option<usize>) {
    let mut world = roster.scene(1000, true);
    if let Some(batch) = batch {
        world.init_resource::<Workers>();
        world.resource_mut::<Workers>().batch = batch;
    }
    let (id, clip) = roster
        .library
        .clips
        .iter()
        .enumerate()
        .find(|(_, c)| !c.looped && c.end_time > 0. && c.speed > 0.)
        .unwrap();
    let name = id.to_string();
    let mut players = world.query::<(Entity, &mut AnimationPlayer, &mut ClipTransition)>();
    let mut expected = Vec::new();
    let mut times = Vec::new();
    let mut hash = blake3::Hasher::new();
    for step in 0..108 {
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1. / 60.));
        expected.clear();
        for (entity, mut player, mut transition) in players.iter_mut(&mut world).step_by(4) {
            player.play_clip(&mut transition, "running", 0.);
            player.play_clip(&mut transition, name.as_str(), 0.1);
            player.time = clip.end_time;
            expected.push(entity);
        }
        let now = Instant::now();
        evaluate(&mut world, batch.is_some());
        let elapsed = now.elapsed().as_nanos();
        let mut messages = world.resource_mut::<Messages<AnimationFinished>>();
        assert_eq!(messages.len(), 250);
        for (message, entity) in messages.drain().zip(&expected) {
            assert_eq!(message.entity, *entity);
            assert_eq!(message.clip_name, name);
        }
        if step >= 12 {
            times.push(elapsed);
        }
        if step < 4 {
            for pose in world.query::<&SkeletonData>().iter(&world) {
                hash.update(bytemuck::cast_slice(&pose.skin_matrices));
            }
        }
    }
    eprintln!("burst_hash,{}", hash.finalize());
    for t in times {
        eprintln!("burst,{t}");
    }
}

fn profile_queries(roster: &Roster, batch: Option<usize>, sweep: bool) {
    let grid = u16::try_from(roster.models.len()).unwrap();
    let mut cases = vec![
        (1, false),
        (grid, false),
        (266, true),
        (1000, true),
        (5000, true),
    ];
    if sweep {
        cases.extend([8, 16, 32, 64, 128].map(|n| (n, true)));
    }
    for (count, independent) in cases {
        let mut world = roster.scene(count, independent);
        if let Some(batch) = batch {
            world.init_resource::<Workers>();
            world.resource_mut::<Workers>().batch = batch;
        }
        let mut stats = Vec::new();
        let mut times = Vec::new();
        let mut hash = blake3::Hasher::new();
        for step in 0..108 {
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1. / 60.));
            let now = Instant::now();
            evaluate(&mut world, batch.is_some());
            let pose = now.elapsed().as_nanos();
            world.run_system_cached(update_bounds).unwrap();
            let bounds = now.elapsed().as_nanos();
            // This measures CPU preparation of the shared asset, not device transfer.
            world.run_system_cached(poses::upload).unwrap();
            let staging = now.elapsed().as_nanos();
            if sweep && step == 0 {
                eprintln!("first,{count},{independent},{pose}");
            }
            if batch.is_some() {
                let (active, rows, guides, bytes) = world.resource_mut::<Workers>().stats();
                assert_eq!(rows, usize::from(count));
                if step >= 12 {
                    stats.push((active, guides, bytes));
                }
            }
            if step >= 12 {
                times.push((pose, bounds - pose, staging - bounds, staging));
            } else if step < 4 {
                for skeleton in world.query::<&SkeletonData>().iter(&world) {
                    hash.update(bytemuck::cast_slice(&skeleton.skin_matrices));
                }
            }
        }
        assert_eq!(
            world
                .query::<&bevy::camera::primitives::Aabb>()
                .iter(&world)
                .count(),
            usize::from(count)
        );
        eprintln!("rigs,{count},{independent},{}", hash.finalize());
        for (active, guides, bytes) in stats {
            eprintln!("cache,{count},{independent},{active},{guides},{bytes}");
        }
        if batch.is_some() && independent && count == 5000 {
            // All warm caches, including those on idle workers, must be
            // invalidated when switching away from local transport.
            let mut workers = world.resource_mut::<Workers>();
            assert!(workers.stats().2 > 0);
            world.insert_resource(RotationSettings {
                method: RotationMethod::ShortestArc,
                ..default()
            });
            world.run_system_cached(animate_parallel).unwrap();
            assert_eq!(world.resource_mut::<Workers>().stats().2, 0);
        }
        for (pose, bounds, upload, total) in times {
            eprintln!("ecs,{count},{independent},{pose},{bounds},{upload},{total}");
        }
    }
}
