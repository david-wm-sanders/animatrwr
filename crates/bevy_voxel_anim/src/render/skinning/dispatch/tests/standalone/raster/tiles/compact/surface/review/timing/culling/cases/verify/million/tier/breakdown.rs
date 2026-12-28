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
    let poses =
        case.fixture
            .split_poses(sampler, &case.model, &case.clip, case.seconds(step), || {
                cpu.mark(|c| &mut c.sample);
            });
    cpu.mark(|c| &mut c.adapt);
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
