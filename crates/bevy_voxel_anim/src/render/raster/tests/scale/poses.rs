//! CPU pose references for the Plan 18 crossover and Plan 25 scale trials.
//! Run each ignored test in its own process with the vanilla installation.
use super::{Fixture, Geometry, Shape};
use crate::render::test_support::{
    culling::posed_bounds,
    scale::fixture::{PHASE_COUNT, phase_seconds},
    scene::running_cowboy,
};
use bevy::prelude::Mat4;
use bevy_rwr_assets::{MAX_BONES, parse_voxel_model};
use std::{path::PathBuf, time::Instant};

#[test]
fn worker_pose_batches_match_serial_across_guide_modes() {
    use crate::{
        animation::parallel::Workers,
        plugin_tests::{arm, clips},
        rotation::GuidePool,
    };
    use bevy::{
        math::Vec3,
        tasks::{ComputeTaskPool, TaskPool},
    };

    ComputeTaskPool::get_or_init(TaskPool::new);
    let model = arm();
    let mut clip = clips().clips[0].clone();
    // The example's normal 90° swing never needs a transport guide. Bring
    // the forearm close to its reverse direction to exercise publication.
    clip.keyframes[1].positions[2] = Vec3::new(0.3, 0.03, 0.);

    let fixture = Fixture::million(Shape::Many, Geometry::Shared);
    let mut serial = crate::PoseSampler::default();
    let mut local = Workers::default();
    let mut shared = Workers::default();
    // 500 independent clocks leave four rows in the final batch.
    local.batch = 16;
    shared.batch = 16;
    shared.pool = Some(GuidePool::new(true));
    for step in 0..PHASE_COUNT {
        let seconds = phase_seconds(&clip, step);
        let expected = fixture.animate(&mut serial, &model, &clip, seconds);
        assert_eq!(expected.len(), 500);
        for workers in [&mut local, &mut shared] {
            let actual = fixture.parallel_poses(workers, &model, &clip, seconds);
            assert_eq!(workers.stats().1, expected.len());
            assert!(
                bytemuck::cast_slice::<_, u8>(&actual) == bytemuck::cast_slice::<_, u8>(&expected),
                "pose rows diverged at phase {step}"
            );
        }
    }
    assert!(local.guide_stats().1 > 0);
    let (builds, guides, _) = shared.guide_stats();
    assert_eq!((builds, guides), (1, 1));
}

#[test]
#[ignore = "8D.3.5 CPU comparison with installed vanilla rigs"]
fn verify_pose_batches() {
    let (cowboy, clip) = running_cowboy();
    let root =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let agent =
        parse_voxel_model(&std::fs::read_to_string(root.join("soldier_agent_female.xml")).unwrap())
            .unwrap();
    for model in [cowboy, agent] {
        let mut original = crate::PoseSampler::default();
        let mut split = crate::PoseSampler::default();
        for (fixture, expected_rows) in [
            (
                Fixture::scaled(10_000_000, Shape::Many, Geometry::Shared),
                5000,
            ),
            (Fixture::vanilla(&model), 1),
        ] {
            for step in 0..PHASE_COUNT {
                let seconds = phase_seconds(&clip, step);
                let expected = fixture.animate(&mut original, &model, &clip, seconds);
                let actual = fixture.split_poses(&mut split, &model, &clip, seconds, || {});
                assert_eq!(expected.len(), expected_rows);
                assert!(
                    bytemuck::cast_slice::<_, u8>(&expected)
                        == bytemuck::cast_slice::<_, u8>(&actual)
                );
            }
        }
    }
}

// Reuse 8D's exact pose inputs and adaptation, without a device or renderer.
// Keep the split replay out of the interleaved pose timings.
#[test]
#[ignore = "Plan 18 CPU-only 10M pose controls with installed vanilla assets"]
fn profile_serial_stress() {
    let (model, clip) = running_cowboy();
    for shape in [Shape::Dense, Shape::Many] {
        let fixture = Fixture::scaled(10_000_000, shape, Geometry::Shared);
        let mut sampler = crate::PoseSampler::default();
        let mut original = crate::PoseSampler::default();
        let mut hash = blake3::Hasher::new();
        let mut times = Vec::new();
        for frame in 0..108 {
            let now = Instant::now();
            let expected =
                fixture.animate(&mut original, &model, &clip, phase_seconds(&clip, frame));
            let pose = now.elapsed().as_nanos();
            let draws = fixture.draws(&expected, false);
            let draw = now.elapsed().as_nanos();
            std::hint::black_box(posed_bounds(&draws, &fixture.bounds));
            let bounds = now.elapsed().as_nanos();
            let start = Instant::now();
            let mut adapt_start = start;
            let actual = fixture.split_poses(
                &mut sampler,
                &model,
                &clip,
                phase_seconds(&clip, frame),
                || {
                    adapt_start = Instant::now();
                },
            );
            let adapt = adapt_start.elapsed().as_nanos();
            assert!(
                bytemuck::cast_slice::<_, u8>(&actual) == bytemuck::cast_slice::<_, u8>(&expected)
            );
            if frame < PHASE_COUNT {
                hash.update(bytemuck::cast_slice(&actual));
            }
            if frame >= 12 {
                times.push((
                    pose,
                    draw - pose,
                    bounds - draw,
                    (adapt_start - start).as_nanos(),
                    adapt,
                ));
            }
        }
        let actors = fixture.jobs.len();
        eprintln!("patches,{actors},{}", hash.finalize());
        for (pose, draw, bounds, sample, adapt) in times {
            eprintln!("stress,{actors},{pose},{draw},{bounds},{sample},{adapt}");
        }
    }
}

// Reuse a single output slice on both sides. Keep synthetic adaptation in
// the interleaved loop, as in 8D. Each range uses global actor indices.
#[test]
#[ignore = "Plan 18 CPU-only slice comparison with installed vanilla assets"]
fn profile_pose_slices() {
    use crate::PoseSampler;
    use bevy::{
        tasks::{ComputeTaskPool, ParallelSliceMut},
        utils::Parallel,
    };
    let batch = crate::animation::parallel::trial();
    let pool = ComputeTaskPool::get();
    let (model, clip) = running_cowboy();
    for shape in [Shape::Dense, Shape::Many] {
        let fixture = Fixture::scaled(10_000_000, shape, Geometry::Shared);
        let actors = fixture.jobs.len();
        let mut output = vec![[Mat4::IDENTITY; MAX_BONES]; actors];
        let chunk = match batch {
            None => actors,
            Some(0) => actors.div_ceil(pool.thread_num()),
            Some(n) => n,
        };
        let seconds = |frame| phase_seconds(&clip, frame);
        let mut reference = PoseSampler::default();
        let expected: Vec<_> = (0..PHASE_COUNT)
            .map(|i| fixture.animate(&mut reference, &model, &clip, seconds(i)))
            .collect();
        let mut hash = blake3::Hasher::new();
        let mut times = Vec::new();
        let mut workers = Parallel::<(PoseSampler, usize)>::default();
        for frame in 0..108 {
            for (_, rows) in workers.iter_mut() {
                *rows = 0;
            }
            let fill = |i: usize, slots: &mut [[Mat4; MAX_BONES]]| {
                let start = i * chunk;
                let range =
                    u32::try_from(start).unwrap()..u32::try_from(start + slots.len()).unwrap();
                let mut worker = workers.borrow_local_mut();
                worker.1 += slots.len();
                let poses =
                    fixture.sample_range(&mut worker.0, &model, &clip, seconds(frame), range);
                for (dst, row) in slots.iter_mut().zip(poses) {
                    *dst = fixture.adapt(&row);
                }
            };
            let now = Instant::now();
            if batch.is_some() {
                output.par_chunk_map_mut(pool, chunk, fill);
            } else {
                fill(0, &mut output);
            }
            let pose = now.elapsed().as_nanos();
            let draws = fixture.draws(&output, false);
            let draw = now.elapsed().as_nanos();
            std::hint::black_box(posed_bounds(&draws, &fixture.bounds));
            let bounds = now.elapsed().as_nanos();
            let active = workers.iter_mut().filter(|w| w.1 > 0).count();
            assert_eq!(workers.iter_mut().map(|w| w.1).sum::<usize>(), actors);
            let bytes = bytemuck::cast_slice::<_, u8>(&output);
            assert_eq!(bytes, bytemuck::cast_slice(&expected[frame % PHASE_COUNT]));
            if frame < PHASE_COUNT {
                hash.update(bytes);
            }
            if frame >= 12 {
                times.push((pose, draw - pose, bounds - draw, active));
            }
        }
        eprintln!("patches,{actors},{}", hash.finalize());
        for (pose, draw, bounds, active) in times {
            eprintln!("slice,{actors},{pose},{draw},{bounds},{active}");
        }
    }
}
