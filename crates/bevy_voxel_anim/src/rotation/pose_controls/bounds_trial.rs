//! Measure the first consumer of matrices in both the plugin and Stage B order.
mod parity;
use super::*;
use crate::bounds::{PosedCenters, apply_centers};
use bevy::camera::primitives::Aabb;

// Only exercise bypass and scale changes during untimed parity runs.
fn vary_render_settings(world: &mut World, frame: usize) {
    if frame < 48 {
        return;
    }
    world.resource_mut::<VoxelRenderSettings>().bypass_skinning = frame < 60;
    let scale = if frame < 72 { 2. } else { 0.5 };
    for mut transform in world.query::<&mut GlobalTransform>().iter_mut(world) {
        *transform = GlobalTransform::from_scale(Vec3::splat(scale));
    }
}

fn fingerprint(world: &mut World, digest: &mut blake3::Hasher, count: usize) {
    let mut draws = 0;
    for bounds in world.query::<&Aabb>().iter(world) {
        for v in [bounds.center, bounds.half_extents] {
            digest.update(bytemuck::bytes_of(&v.to_array()));
        }
        draws += 1;
    }
    assert_eq!(draws, count);
    // Public hosts also allocate point buffers. The isolated trial only has poses.
    let poses = world.query::<&crate::BillboardBuffers>().iter(world).next();
    let buffers = world.resource::<Assets<ShaderBuffer>>();
    let buffer = if let Some(draw) = poses {
        buffers.get(&draw.poses).unwrap()
    } else {
        assert_eq!(buffers.len(), 1);
        buffers.iter().next().unwrap().1
    };
    let rows = buffer.cast_slice::<poses::Pose>().unwrap();
    assert_eq!(rows.len(), count);
    digest.update(bytemuck::cast_slice(rows));
}

fn scene(
    roster: &Roster,
    count: u16,
    independent: bool,
    batch: Option<usize>,
    fused: bool,
) -> World {
    let mut world = roster.scene(count, independent);
    if let Some(n) = batch {
        world.init_resource::<Workers>();
        world.resource_mut::<Workers>().batch = n;
    }
    if fused {
        let roots: Vec<_> = world
            .query_filtered::<Entity, With<BoneBounds>>()
            .iter(&world)
            .collect();
        world.insert_batch(roots.into_iter().map(|e| (e, PosedCenters::default())));
    }
    world
}

// Leave the original handoff comparison available without the staging variable.
fn stage(world: &mut World, chunk: Option<usize>) {
    if let Some(chunk) = chunk {
        world
            .run_system_cached_with(poses::staging::upload_ranges, chunk)
            .unwrap();
    } else {
        world.run_system_cached(poses::upload).unwrap();
    }
}

#[test]
#[ignore = "Plan 18 CPU-only matrix handoff, with installed vanilla models"]
fn profile_bounds_handoff() {
    let batch = trial();
    let fused = match std::env::var("RWR_POSE_BOUNDS").unwrap().as_str() {
        "fused" => true,
        "separate" => false,
        _ => panic!("expected fused or separate"),
    };
    assert!(!fused || batch.is_some());
    let verify = std::env::var_os("RWR_POSE_VERIFY").is_some();
    let staging = std::env::var("RWR_POSE_STAGING").ok();
    let chunk = match staging.as_deref() {
        None | Some("current") => None,
        Some(n) => Some(n.parse::<usize>().unwrap()),
    };
    let roster = Roster::load();
    let grid = u16::try_from(roster.models.len()).unwrap();
    for (count, independent) in [
        (1, false),
        (64, true),
        (128, true),
        (266, true),
        (grid, false),
        (1000, true),
        (5000, true),
    ] {
        for order in ["plugin", if staging.is_some() { "paused" } else { "prior" }] {
            let mut world = scene(&roster, count, independent, batch, fused);
            if order == "paused" {
                for mut player in world.query::<&mut AnimationPlayer>().iter_mut(&mut world) {
                    player.playing = false;
                }
            }
            let update = |world: &mut World| {
                if fused {
                    world.run_system_cached(apply_centers).unwrap();
                } else {
                    world.run_system_cached(update_bounds).unwrap();
                }
            };
            let staging_first = matches!(order, "plugin" | "paused");
            let mut skin = blake3::Hasher::new();
            let mut output = blake3::Hasher::new();
            let mut times = Vec::new();
            for frame in 0..108 {
                world
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f64(1. / 60.));
                if verify {
                    vary_render_settings(&mut world, frame);
                }
                let start = Instant::now();
                evaluate(&mut world, batch.is_some());
                let pose = start.elapsed().as_nanos();
                let first = if staging_first {
                    stage(&mut world, chunk);
                    let split = start.elapsed().as_nanos();
                    update(&mut world);
                    split
                } else {
                    update(&mut world);
                    let split = start.elapsed().as_nanos();
                    stage(&mut world, chunk);
                    split
                };
                let total = start.elapsed().as_nanos();
                let (upload, bounds) = if staging_first {
                    (first - pose, total - first)
                } else {
                    (total - first, first - pose)
                };
                let mut guides = 0;
                if let Some(mut workers) = world.get_resource_mut::<Workers>() {
                    let (_, rows, retained, _) = workers.stats();
                    assert_eq!(rows, usize::from(count));
                    guides = retained;
                }
                times.push((pose, upload, bounds, total, guides));
                if frame < 4 {
                    for skeleton in world.query::<&SkeletonData>().iter(&world) {
                        skin.update(bytemuck::cast_slice(&skeleton.skin_matrices));
                    }
                }
                if verify || frame < 4 || frame == 107 {
                    fingerprint(&mut world, &mut output, usize::from(count));
                }
            }
            eprintln!(
                "handoff_hash,{order},{count},{},{}",
                skin.finalize(),
                output.finalize()
            );
            for (pose, upload, bounds, total, guides) in times {
                eprintln!("handoff,{order},{count},{pose},{upload},{bounds},{total},{guides}");
            }
        }
    }
}

// Select actual keys that enter transport on the reference rig. Keep the
// selection and synthetic clip switches outside measured system calls.
fn reversal_keys(roster: &Roster) -> Vec<(String, f32)> {
    let mut pose = SkeletonData::default();
    let keys: Vec<_> = roster
        .library
        .clips
        .iter()
        .enumerate()
        .filter_map(|(id, clip)| {
            let mut probe = PoseSampler::default();
            clip.keyframes.iter().find_map(|frame| {
                probe.sample_paused_pose(
                    &mut pose,
                    &roster.models[roster.cowboy],
                    clip,
                    frame.time,
                );
                (probe.builds > 0).then(|| (id.to_string(), frame.time))
            })
        })
        .take(40)
        .collect();
    assert_eq!(keys.len(), 40);
    keys
}

#[test]
#[ignore = "Plan 18 guide sharing. Use the threaded release roster fixture"]
fn profile_guide_sharing() {
    let batch = trial().unwrap();
    let policy = std::env::var("RWR_POSE_GUIDES").unwrap();
    let verify = std::env::var_os("RWR_POSE_VERIFY").is_some();
    let roster = Roster::load();
    let keys = reversal_keys(&roster);
    let grid = u16::try_from(roster.models.len()).unwrap();
    for (case, n) in [
        ("grid", grid),
        ("mixed", 1000),
        ("many", 5000),
        ("switch", 1000),
    ] {
        let mut world = scene(&roster, n, case != "grid", Some(batch), true);
        world.resource_mut::<Workers>().pool = match policy.as_str() {
            "local" => None,
            "snapshot" => Some(crate::rotation::GuidePool::new(false)),
            "live" => Some(crate::rotation::GuidePool::new(true)),
            _ => panic!("expected local, snapshot or live"),
        };
        let mut output = blake3::Hasher::new();
        let mut skin = blake3::Hasher::new();
        let mut times = Vec::new();
        for frame in 0..108 {
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1. / 60.));
            if case == "switch" && frame % 12 == 0 {
                for (i, mut player) in world
                    .query::<&mut AnimationPlayer>()
                    .iter_mut(&mut world)
                    .enumerate()
                {
                    let (name, t) = &keys[(frame / 12 * 5 + i % 5) % keys.len()];
                    player.clip_name.clone_from(name);
                    player.time = *t;
                    player.playing = false;
                }
            }
            if verify {
                vary_render_settings(&mut world, frame);
            }
            let start = Instant::now();
            evaluate(&mut world, true);
            let pose = start.elapsed().as_nanos();
            stage(&mut world, (n >= 1000).then_some(64));
            world.run_system_cached(apply_centers).unwrap();
            let total = start.elapsed().as_nanos();
            let (builds, count, bytes) = world.resource_mut::<Workers>().guide_stats();
            times.push((pose, total, builds, count, bytes));
            if frame < 4 {
                for skeleton in world.query::<&SkeletonData>().iter(&world) {
                    skin.update(bytemuck::cast_slice(&skeleton.skin_matrices));
                }
            }
            if verify || frame % 12 == 0 || frame == 107 {
                fingerprint(&mut world, &mut output, usize::from(n));
            }
        }
        eprintln!(
            "guide_hash,{case},{n},{},{}",
            skin.finalize(),
            output.finalize()
        );
        for (pose, total, builds, count, bytes) in times {
            eprintln!("guide_time,{case},{pose},{total},{builds},{count},{bytes}");
        }
    }
}
