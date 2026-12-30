//! Deterministic, mixed-rig playback against the serial ECS systems.
use super::*;
use crate::animation::parallel::{
    Demand, PLAYBACK_BATCH_SIZE,
    contiguous::{self, Contiguous},
};
use crate::{LoopMode, RotationMethod, RotationSettings, TransportRange, plugin_tests};

fn prepare(world: &mut World) -> Handle<VoxelAnimationAsset> {
    let mut arm = plugin_tests::clips();
    arm.clips[0].looped = false;
    let arm = world.resource_mut::<Assets<VoxelAnimationAsset>>().add(arm);
    let model = plugin_tests::arm();
    let boxes = BoneBounds::new(&model.points);
    let model = world.resource_mut::<Assets<VoxelModelAsset>>().add(model);
    let mut roots = world.query::<(
        &mut VoxelModelRef,
        &mut BoneBounds,
        &mut AnimationSet,
        &mut AnimationPlayer,
    )>();
    let mut players = roots.iter_mut(world);
    let library = players.next().unwrap().2.0.clone();
    for (mut rig, mut bounds, mut clips, mut player) in players.step_by(4) {
        rig.0 = model.clone();
        *bounds = boxes.clone();
        clips.0 = arm.clone();
        player.clip_name = "swing".into();
        player.time = 1.99;
        player.speed = 1.;
    }
    library
}

fn controls(world: &mut World, frame: usize, library: &Handle<VoxelAnimationAsset>) {
    if matches!(frame, 4 | 12) {
        world.insert_resource(LoopMode(frame == 4));
    }
    if matches!(frame, 16 | 19 | 21) {
        let method = match frame {
            16 => RotationMethod::ShortestArc,
            19 => RotationMethod::CorrectedSlerp,
            _ => RotationMethod::LocalTransport,
        };
        world.insert_resource(RotationSettings {
            method,
            range: TransportRange::new(145., 170.).unwrap(),
        });
    }
    if frame == 30 {
        // Replace key content in memory under the same handle and clip name.
        let mut assets = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let anim = assets.get_mut(library).unwrap().into_inner();
        let index = anim.name_to_index["walking"];
        anim.clips[index].keyframes[0].positions[6].z += 2.;
    }
    for (i, (mut p, mut t)) in world
        .query::<(&mut AnimationPlayer, &mut ClipTransition)>()
        .iter_mut(world)
        .enumerate()
    {
        match frame {
            6 if i % 3 == 0 => p.playing = false,
            8 => {
                p.time = 0.035;
                p.speed = -1.;
                p.playing = true;
            }
            14 if p.clip_name != "swing" => p.play_clip(&mut t, "running", 0.15),
            22 if p.clip_name != "swing" => p.play_clip(&mut t, "walking", 0.1),
            28 => {
                p.time = 0.;
                p.playing = false;
            }
            32 => {
                p.speed = 1.;
                p.playing = true;
            }
            _ => {}
        }
    }
}

fn digest(
    world: &mut World,
    count: usize,
    actor_id: impl Fn(Entity) -> u64,
) -> (blake3::Hash, usize) {
    let mut h = blake3::Hasher::new();
    if world.contains_resource::<poses::PoseTable>() {
        fingerprint(world, &mut h, count);
    }
    for (entity, pose, p, t) in world
        .query::<(Entity, &SkeletonData, &AnimationPlayer, &ClipTransition)>()
        .iter(world)
    {
        h.update(&actor_id(entity).to_le_bytes());
        h.update(bytemuck::cast_slice(&pose.particle_positions));
        h.update(bytemuck::cast_slice(&pose.bone_matrices));
        h.update(bytemuck::cast_slice(&pose.skin_matrices));
        h.update(p.clip_name.as_bytes());
        h.update(bytemuck::cast_slice(&[p.time, p.speed]));
        h.update(&[u8::from(p.playing), u8::from(t.outgoing.is_some())]);
        if let Some(old) = &t.outgoing {
            h.update(old.clip_name.as_bytes());
            h.update(bytemuck::cast_slice(&[
                old.time,
                old.speed,
                old.elapsed,
                old.duration,
            ]));
            h.update(&[u8::from(old.playing)]);
        }
    }
    let mut messages = world.resource_mut::<Messages<AnimationFinished>>();
    let events = messages.len();
    for m in messages.drain() {
        h.update(&actor_id(m.entity).to_le_bytes());
        h.update(m.clip_name.as_bytes());
    }
    (h.finalize(), events)
}

fn replay(
    roster: &Roster,
    count: u16,
    policy: &str,
    chunk: Option<usize>,
) -> Vec<(blake3::Hash, usize)> {
    let parallel = policy != "serial";
    let centers = parallel && policy != "gather";
    let mut world = scene(
        roster,
        count,
        true,
        parallel.then_some(PLAYBACK_BATCH_SIZE),
        centers,
    );
    match policy {
        "gather" => world.insert_resource(Contiguous::Gather),
        "fused" => world.insert_resource(Contiguous::Fused),
        "guard" => world.insert_resource(poses::staging::Filter::Guard),
        "mask" => world.insert_resource(poses::staging::Filter::Mask),
        "demand" => {
            world.insert_resource(poses::staging::Filter::Mask);
            world.insert_resource(Demand::new(512, 384));
        }
        _ => {}
    }
    if policy == "live" {
        world.resource_mut::<Workers>().pool = Some(crate::rotation::GuidePool::new(true));
    }
    let library = prepare(&mut world);
    let mut frames = Vec::new();
    let mut switches = 0;
    let mut last = false;
    for frame in 0..40 {
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1. / 60.));
        controls(&mut world, frame, &library);
        if world.contains_resource::<Contiguous>() {
            world.run_system_cached(contiguous::animate).unwrap();
        } else {
            evaluate(&mut world, parallel);
        }
        if policy != "fused" {
            stage(&mut world, chunk);
        }
        if centers {
            world.run_system_cached(apply_centers).unwrap();
        } else {
            world.run_system_cached(update_bounds).unwrap();
        }
        if let Some(demand) = world.get_resource::<Demand>() {
            switches += usize::from(last != demand.parallel);
            last = demand.parallel;
            if frame == 16 {
                // Even inactive workers must drop local transport guides.
                assert_eq!(world.resource_mut::<Workers>().stats().2, 0);
            }
        }
        frames.push(digest(&mut world, usize::from(count), Entity::to_bits));
    }
    if policy == "demand" {
        if count < 512 {
            assert_eq!(switches, 0);
        } else {
            assert!(switches >= 3, "expected entry, pause and re-entry");
        }
    }
    frames
}

#[test]
#[ignore = "Plan 18 threaded CPU playback verification with installed vanilla assets"]
fn verify_parallel_playback() {
    assert_eq!(trial(), Some(PLAYBACK_BATCH_SIZE));
    let roster = Roster::load();
    for n in [274, 1000, 5000] {
        let expected = replay(&roster, n, "serial", None);
        let events = expected.iter().map(|row| row.1).sum::<usize>();
        assert!(events >= usize::from(n) / 4);
        for policy in [
            "local", "live", "gather", "fused", "guard", "mask", "demand",
        ] {
            let chunks: &[Option<usize>] = match policy {
                "gather" | "fused" => &[None],
                "guard" | "mask" | "demand" => &[Some(poses::staging::STAGING_ROWS)],
                _ => &[None, Some(16), Some(poses::staging::STAGING_ROWS)],
            };
            for &chunk in chunks {
                let actual = replay(&roster, n, policy, chunk);
                for (frame, (a, b)) in actual.iter().zip(&expected).enumerate() {
                    assert_eq!(a, b, "{n} {policy} {chunk:?} frame {frame}");
                }
            }
        }
        eprintln!("parity,{n},{events},{}", expected.last().unwrap().0);
    }
}

#[cfg(all(feature = "parallel-playback", not(target_arch = "wasm32")))]
mod public {
    use super::*;
    use bevy::{ecs::entity::EntityHashMap, time::TimeUpdateStrategy};

    fn spawn(
        world: &mut World,
        roster: &Roster,
        count: u16,
    ) -> (Handle<VoxelAnimationAsset>, EntityHashMap<u64>) {
        let mut models = world.resource_mut::<Assets<VoxelModelAsset>>();
        let rigs: Vec<_> = roster
            .models
            .iter()
            .map(|m| models.add(m.clone()))
            .collect();
        let arm = models.add(plugin_tests::arm());
        let mut clips = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let library = clips.add(roster.library.clone());
        let mut once = plugin_tests::clips();
        once.clips[0].looped = false;
        let swing = clips.add(once);
        // Bevy also allocates entities for resources. Compare by roster index
        // across independent apps, retaining the order of actors and events.
        let mut ids = EntityHashMap::default();
        let mut commands = world.commands();
        for i in 0..count {
            let (model, animations, player) = if i % 4 == 1 {
                (
                    &arm,
                    &swing,
                    AnimationPlayer {
                        clip_name: "swing".into(),
                        time: 1.99,
                        speed: 1.,
                        playing: true,
                    },
                )
            } else {
                (
                    &rigs[usize::from(i) % rigs.len()],
                    &library,
                    roster.player(i, count, true),
                )
            };
            let actor = spawn_voxel_character_with_playback(
                &mut commands,
                model.clone(),
                animations.clone(),
                Transform::IDENTITY,
                player,
            );
            ids.insert(actor, u64::from(i));
        }
        (library, ids)
    }

    fn run(
        roster: &Roster,
        count: u16,
        rendered: bool,
        execution: VoxelPlaybackExecution,
    ) -> Vec<(blake3::Hash, usize)> {
        let mut app = App::new();
        if execution == VoxelPlaybackExecution::Parallel {
            app.insert_resource(execution);
        }
        if rendered {
            app = plugin_tests::full_host_with(app);
        } else {
            app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
        }
        let status = app.world().resource::<VoxelPlaybackStatus>();
        assert_eq!(status.effective, execution);
        assert_eq!(status.fallback, None);
        assert_eq!(
            app.world().contains_resource::<poses::PoseTable>(),
            rendered
        );
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 60.,
        )));
        app.update();
        let (library, ids) = spawn(app.world_mut(), roster, count);
        app.world_mut().flush();
        let mut frames = Vec::new();
        for frame in 0..40 {
            controls(app.world_mut(), frame, &library);
            app.update();
            let world = app.world_mut();
            assert_eq!(
                world.query::<&SkeletonData>().iter(world).count(),
                usize::from(count)
            );
            frames.push(digest(world, usize::from(count), |entity| ids[&entity]));
        }
        // The actors are paused when the walking key changes under the same handle.
        assert_eq!(frames[28], frames[29]);
        assert_ne!(frames[29], frames[30]);
        frames
    }

    #[test]
    #[ignore = "Public playback parity with installed vanilla assets and a fresh worker pool"]
    fn mixed_rigs() {
        assert_eq!(trial(), Some(PLAYBACK_BATCH_SIZE));
        let roster = Roster::load();
        for count in [274, 1000, 5000] {
            for rendered in [false, true] {
                let expected = run(&roster, count, rendered, VoxelPlaybackExecution::Serial);
                let actual = run(&roster, count, rendered, VoxelPlaybackExecution::Parallel);
                let events = expected.iter().map(|row| row.1).sum::<usize>();
                assert_eq!(events, (1..count).step_by(4).count());
                for (frame, (a, b)) in actual.iter().zip(&expected).enumerate() {
                    assert_eq!(a, b, "{count} rendered={rendered} frame {frame}");
                }
                eprintln!(
                    "public,{count},{rendered},{events},{}",
                    expected.last().unwrap().0
                );
            }
        }
    }
}
