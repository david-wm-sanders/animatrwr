//! Measure the GPU interval separately from serial submit-to-completion
//! wall time. The detailed replay uses one timestamp per phase boundary.
use super::*;
use std::time::Instant;

pub(super) const WARM: usize = 12;
pub(super) const N: usize = 36;

pub(super) struct Clock {
    pub(super) queries: wgpu::QuerySet,
    labels: Vec<usize>,
    pub(super) wall: Vec<u128>,
}

pub(super) fn read_ticks(gpu: &RenderResources, queries: &wgpu::QuerySet) -> Vec<u64> {
    let result = gpu.0.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(queries.count()) * 8,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.0.create_command_encoder(&default());
    encoder.resolve_query_set(queries, 0..queries.count(), &result, 0);
    gpu.1.submit([encoder.finish()]);
    read::<u64>(gpu, &result)
}

impl Clock {
    fn new(gpu: &RenderResources, replay: &Replay) -> Self {
        Self::phases(gpu, replay.labels.clone())
    }

    pub(super) fn phases(gpu: &RenderResources, labels: Vec<usize>) -> Self {
        let count = u32::try_from((labels.len() + 3) * N).unwrap();
        assert!(count <= wgpu::QUERY_SET_MAX_QUERIES);
        let queries = gpu
            .0
            .wgpu_device()
            .create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count,
            });
        Self {
            queries,
            labels,
            wall: Vec::new(),
        }
    }

    pub(super) fn report(&self, gpu: &RenderResources, name: &str, variant: &str) {
        let ticks = read_ticks(gpu, &self.queries);
        let scale = f64::from(gpu.1.get_timestamp_period());
        let ns = |a: u64, b: u64| f64::from(u32::try_from(b - a).unwrap()) * scale;
        assert_eq!(self.wall.len(), N);
        for (i, row) in ticks.chunks_exact(self.labels.len() + 3).enumerate() {
            assert!(row[1] > row[0]);
            let mut phases = [0.; PHASES];
            for (&phase, pair) in self.labels.iter().zip(row[2..].windows(2)) {
                phases[phase] += ns(pair[0], pair[1]);
            }
            let [skin, project, bin, shade, collect, resolve] = phases;
            eprintln!(
                "ns,{name},{variant},{i},{},{},{skin},{project},{bin},{shade},{collect},{resolve}",
                ns(row[0], row[1]),
                self.wall[i]
            );
        }
    }
}

// Two independent staged series measure A/A noise. Run the same variants
// in reverse order on the return leg of each pair, with identical inputs.
pub(super) fn measure(
    app: &mut App,
    gpu: &RenderResources,
    name: &str,
    cases: &[(&str, &[Replay])],
) {
    // Establish the A/A floor first. Keep a second control in the
    // comparison series to expose drift and order effects.
    run(app, gpu, name, &[("aa1", cases[0].1), ("aa2", cases[0].1)]);
    run(app, gpu, name, cases);
}

fn run(app: &mut App, gpu: &RenderResources, name: &str, cases: &[(&str, &[Replay])]) {
    let mut clocks: Vec<_> = cases
        .iter()
        .map(|(_, frames)| Clock::new(gpu, &frames[0]))
        .collect();
    let reverse = std::env::var_os("RWR_REVERSE").is_some();
    for (label, frames) in cases {
        let first = &frames[0];
        assert!(
            frames.iter().all(|f| f.labels == first.labels
                && f.calls == first.calls
                && f.bytes == first.bytes)
        );
        eprintln!("resident,{name},{label},{},{}", first.bytes, first.calls);
    }
    let start = gpu_benchmark::completed(app);
    // Consecutive blocks model steady playback. Alternating every frame
    // is a separate diagnostic: the first grid after a switch costs more.
    let interleave = std::env::var_os("RWR_INTERLEAVE").is_some();
    let block = WARM + 2 * N;
    for index in 0..block * cases.len() {
        let (step, pos) = if interleave {
            (index / cases.len(), index % cases.len())
        } else {
            (index % block, index / block)
        };
        let detailed = step >= WARM + N;
        let sample = step.saturating_sub(WARM) % N;
        let i = if reverse ^ (interleave && step % 2 == 1) {
            cases.len() - 1 - pos
        } else {
            pos
        };
        let (_, frames) = cases[i];
        let replay = &frames[step % frames.len()];
        let clock = &mut clocks[i];
        let base = sample * (clock.labels.len() + 3) + usize::from(detailed) * 2;
        let stamp = |e: &mut wgpu::CommandEncoder, index| {
            if step >= WARM {
                e.write_timestamp(&clock.queries, u32::try_from(base + index).unwrap());
            }
        };
        let now = Instant::now();
        let mut encoder = gpu.0.create_command_encoder(&default());
        stamp(&mut encoder, 0);
        let mut j = 0;
        replay.run(&mut encoder, &mut |e| {
            j += 1;
            if detailed {
                stamp(e, j);
            }
        });
        assert_eq!(j, clock.labels.len());
        if !detailed {
            stamp(&mut encoder, 1);
        }
        gpu.1.submit([encoder.finish()]);
        app.update();
        if step >= WARM && !detailed {
            clock.wall.push(now.elapsed().as_nanos());
        }
    }
    assert_eq!(
        gpu_benchmark::completed(app) - start,
        u32::try_from(block * cases.len()).unwrap()
    );
    for ((label, _), clock) in cases.iter().zip(clocks) {
        clock.report(gpu, name, label);
    }
}
