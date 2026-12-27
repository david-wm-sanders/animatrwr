//! 8D.3.5. Isolate CPU batches and GPU binning in the phase replay.
//! The serial measurement keeps the original interleaved animation loop.
use super::*;

// Extra stamps share neither slots nor a query set with the original clock.
// Ten pages need 3,240 extra timestamps, below the 4,096 limit.
pub(super) const STAMPS: usize = 9;

pub(super) struct Bins {
    queries: wgpu::QuerySet,
    pages: usize,
}

impl Bins {
    pub(super) fn new(gpu: &RenderResources, pages: usize) -> Self {
        let count = count(STAMPS * pages * N);
        assert!(count <= wgpu::QUERY_SET_MAX_QUERIES);
        Self {
            pages,
            queries: gpu
                .0
                .wgpu_device()
                .create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("Binning breakdown"),
                    ty: wgpu::QueryType::Timestamp,
                    count,
                }),
        }
    }

    pub(super) fn stamp(&self, e: &mut Encoder, frame: usize, page: usize, index: usize) {
        assert!(index < STAMPS);
        e.write_timestamp(
            &self.queries,
            count((frame * self.pages + page) * STAMPS + index),
        );
    }

    pub(super) fn report(&self, gpu: &RenderResources) {
        let ticks = clock::read_ticks(gpu, &self.queries);
        assert_eq!(ticks.len(), N * self.pages * STAMPS);
        let scale = f64::from(gpu.1.get_timestamp_period());
        for (frame, row) in ticks.chunks_exact(self.pages * STAMPS).enumerate() {
            let mut times = [0.; STAMPS - 1];
            for page in row.as_chunks::<STAMPS>().0 {
                for (sum, pair) in times.iter_mut().zip(page.windows(2)) {
                    *sum += f64::from(u32::try_from(pair[1] - pair[0]).unwrap()) * scale;
                }
            }
            let [
                directory,
                clear,
                count,
                local,
                totals,
                offsets,
                scatter,
                order,
            ] = times;
            eprintln!("order_ns,{frame},{order}");
            eprintln!(
                "bin_ns,{frame},{directory},{clear},{count},{local},{totals},{offsets},{scatter}"
            );
        }
    }
}

pub(super) fn stamper(bins: Option<&Bins>, sample: usize, page: usize) -> impl FnMut(&mut Encoder) {
    let mut index = 0;
    move |e| {
        if let Some(bins) = bins {
            bins.stamp(e, sample, page, index);
            index += 1;
        }
    }
}

#[derive(Default)]
pub(super) struct Cpu {
    last: Option<Instant>,
    pub sample: u128,
    pub adapt: u128,
    pub draws: u128,
    pub bounds: u128,
    pub selection: u128,
    pub plans: u128,
    pub links: u128,
    pub remap: u128,
    pub uploads: u128,
    pub job_prep: u128,
    pub job_write: u128,
    pub projection: u128,
    pub encode: u128,
    pub submit: u128,
}

impl Cpu {
    pub(super) fn start(now: Instant) -> Self {
        Self {
            last: Some(now),
            ..default()
        }
    }

    // Charge the interval since the previous mark, accumulating page costs.
    pub(super) fn mark(&mut self, field: fn(&mut Self) -> &mut u128) {
        if let Some(last) = self.last {
            let now = Instant::now();
            *field(self) += now.duration_since(last).as_nanos();
            self.last = Some(now);
        }
    }

    pub(super) fn report(&self, frame: usize) {
        eprintln!("submit_ns,{frame},{}", self.submit);
        let Self {
            sample,
            adapt,
            draws,
            bounds,
            selection,
            plans,
            links,
            remap,
            uploads,
            job_write,
            projection,
            encode,
            ..
        } = self;
        let uploads = uploads + job_write;
        eprintln!(
            "setup_ns,{frame},{sample},{adapt},{draws},{bounds},{selection},{plans},{links},{remap},{uploads},{projection},{encode}"
        );
    }
}

pub(super) fn animate(
    case: &Case,
    sampler: &mut crate::PoseSampler,
    step: usize,
    trace: bool,
    now: Instant,
) -> (Vec<[Mat4; MAX_BONES]>, Cpu) {
    if !trace {
        return (case.animate(sampler, step), Cpu::default());
    }
    let mut cpu = Cpu::start(now);
    let poses = split_poses(case, sampler, step, &mut cpu);
    (poses, cpu)
}

// Keep sampling and synthetic adaptation together on each worker. Include
// output allocation in the wall clock as in Case::animate. Diagnostic sample
// time includes adaptation here, so compare the combined pose_ns field.
pub(super) fn parallel_poses(
    case: &Case,
    pool: &mut crate::animation::parallel::Workers,
    step: usize,
    trace: bool,
    now: Instant,
) -> (Vec<[Mat4; MAX_BONES]>, Cpu) {
    let mut cpu = if trace {
        Cpu::start(now)
    } else {
        Cpu::default()
    };
    let mut output = vec![[Mat4::IDENTITY; MAX_BONES]; case.fixture.jobs.len()];
    pool.fill_ranges(&mut output, |sampler, start, rows| {
        let range = count(start)..count(start + rows.len());
        let poses =
            case.fixture
                .sample_range(sampler, &case.model, &case.clip, case.seconds(step), range);
        for (row, pose) in rows.iter_mut().zip(poses) {
            *row = case.fixture.adapt(&pose);
        }
    });
    cpu.mark(|p| &mut p.sample);
    (output, cpu)
}

fn split_poses(
    case: &Case,
    sampler: &mut crate::PoseSampler,
    step: usize,
    cpu: &mut Cpu,
) -> Vec<[Mat4; MAX_BONES]> {
    let mut poses: Vec<_> = case
        .fixture
        .sample_poses(sampler, &case.model, &case.clip, case.seconds(step))
        .collect();
    cpu.mark(|c| &mut c.sample);
    for row in &mut poses {
        *row = case.fixture.adapt(row);
    }
    cpu.mark(|c| &mut c.adapt);
    poses
}

pub(super) fn report(
    gpu: &RenderResources,
    name: &str,
    label: &str,
    clock: &Clock,
    cpu: &[(u128, u128)],
    bins: Option<&Bins>,
    setup: &[Cpu],
) {
    for (sample, (pose, encode)) in cpu.iter().enumerate() {
        eprintln!("cpu,{label},{sample},{pose},{encode}");
    }
    clock.report(gpu, name, label);
    for (frame, intervals) in setup.iter().enumerate() {
        eprintln!(
            "jobs_ns,{label},{frame},{},{}",
            intervals.job_prep, intervals.job_write
        );
    }
    if let Some(bins) = bins {
        assert_eq!(setup.len(), N);
        for (frame, intervals) in setup.iter().enumerate() {
            intervals.report(frame);
        }
        bins.report(gpu);
    }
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
    for (name, model) in [("cowboy", cowboy), ("agent", agent)] {
        let mut case = Case {
            name: name.to_owned(),
            model,
            clip: clip.clone(),
            fixture: Fixture::scaled(10_000_000, Shape::Many, Geometry::Shared),
            motion: Motion::Fixed,
            mode: Mode::Batched,
            overlap: false,
        };
        let mut original = crate::PoseSampler::default();
        let mut split = crate::PoseSampler::default();
        for synthetic in [true, false] {
            if !synthetic {
                case.fixture = Fixture::vanilla(&case.model);
            }
            for step in 0..PHASE_COUNT {
                let expected = case.animate(&mut original, step);
                let actual = split_poses(&case, &mut split, step, &mut Cpu::default());
                assert_eq!(expected.len(), if synthetic { 5000 } else { 1 });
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
        let case = Case {
            name: "10M".into(),
            model: model.clone(),
            clip: clip.clone(),
            fixture: Fixture::scaled(10_000_000, shape, Geometry::Shared),
            motion: Motion::Fixed,
            mode: Mode::Batched,
            overlap: false,
        };
        let mut sampler = crate::PoseSampler::default();
        let mut original = crate::PoseSampler::default();
        let mut hash = blake3::Hasher::new();
        let mut times = Vec::new();
        for frame in 0..108 {
            let now = Instant::now();
            let expected = case.animate(&mut original, frame);
            let pose = now.elapsed().as_nanos();
            let draws = case.fixture.draws(&expected, false);
            let draw = now.elapsed().as_nanos();
            std::hint::black_box(posed_bounds(&draws, &case.fixture.bounds));
            let bounds = now.elapsed().as_nanos();
            let mut cpu = Cpu::start(Instant::now());
            let actual = split_poses(&case, &mut sampler, frame, &mut cpu);
            assert!(
                bytemuck::cast_slice::<_, u8>(&actual) == bytemuck::cast_slice::<_, u8>(&expected)
            );
            if frame < PHASE_COUNT {
                hash.update(bytemuck::cast_slice(&actual));
            }
            if frame >= 12 {
                times.push((pose, draw - pose, bounds - draw, cpu.sample, cpu.adapt));
            }
        }
        let actors = case.fixture.jobs.len();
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
        let seconds = |frame: usize| {
            f32::from(u16::try_from(frame % PHASE_COUNT).unwrap()) * 0.25 * clip.end_time
                / clip.speed
        };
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
                let range = count(start)..count(start + slots.len());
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
