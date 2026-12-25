//! Prebuild matched pipelines and auto-layout bindings outside the clocks.
use super::*;

type Variant = (ComputePipeline, BindGroup);

pub(crate) struct QueueVariants([Variant; 2]);

impl QueueVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live) -> Self {
        assert!(gpu.0.features().contains(wgpu::Features::SUBGROUP));
        let queue = live.filter.as_ref().unwrap().active.as_ref().unwrap();
        Self([
            (queue.pipeline.clone(), queue.group.clone()),
            queue.grouped(gpu, &live.page),
        ])
    }

    pub(crate) fn select(&self, live: &mut Live, grouped: bool) {
        let queue = live.filter.as_mut().unwrap().active.as_mut().unwrap();
        (queue.pipeline, queue.group) = self.0[usize::from(grouped)].clone();
    }
}

// One resident page, two count/scatter pairs. Swap the handles together
// only on a transition. The live pair stays installed through scatter.
pub(crate) struct BinVariants {
    alternate_count: Variant,
    alternate_scatter: Variant,
    alternate_totals: Variant,
    grouped: bool,
    wave: bool,
}

impl BinVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live, records: &Buffer) -> Option<Self> {
        if !gpu.0.features().contains(wgpu::Features::SUBGROUP) {
            return None;
        }
        assert_eq!(live.kernels.count_rounds, 0);
        assert!(!live.kernels.trace_waves);
        let p = &live.page;
        let inputs = counter_inputs(records, &p.cursors, &p.status, &p.directory);
        let count = grouped_counter(gpu, p.layout.style, 2);
        let count_group = bind(gpu, &count, &inputs);
        let mut inputs = inputs.to_vec();
        inputs.extend([(5, &p.headers), (8, &p.ids)]);
        let scatter = grouped_scatter(gpu, p.layout.style);
        let scatter_group = bind(gpu, &scatter, &inputs);
        let totals = kernel(gpu, SOURCE, "wave_totals", Some("WAVE_SCAN"));
        let totals_group = bind(gpu, &totals, &[(6, &p.sums), (7, &p.status), (8, &p.ids)]);
        Some(Self {
            alternate_count: (count, count_group),
            alternate_scatter: (scatter, scatter_group),
            alternate_totals: (totals, totals_group),
            grouped: false,
            wave: false,
        })
    }

    pub(crate) fn selected(&self) -> (bool, bool) {
        (self.grouped, self.wave)
    }

    pub(crate) fn select(&mut self, live: &mut Live, grouped: bool, wave: bool) {
        let k = &mut live.kernels;
        let g = &mut live.page.groups;
        let swap = |alt: &mut Variant, pipeline: &mut ComputePipeline, group: &mut BindGroup| {
            std::mem::swap(&mut alt.0, pipeline);
            std::mem::swap(&mut alt.1, group);
        };
        if self.grouped != grouped {
            swap(&mut self.alternate_count, &mut k.count, &mut g[0]);
            swap(&mut self.alternate_scatter, &mut k.scatter, &mut g[4]);
            k.count_rounds = if grouped { 2 } else { 0 };
            self.grouped = grouped;
        }
        if self.wave != wave {
            swap(&mut self.alternate_totals, &mut k.scan[1], &mut g[2]);
            self.wave = wave;
        }
    }
}

pub(crate) struct ScanVariants {
    local: [Variant; 2],
    totals: [Variant; 2],
}

impl ScanVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live) -> Self {
        assert!(gpu.0.features().contains(wgpu::Features::SUBGROUP));
        let p = &live.page;
        let pair = |index: usize, name, inputs: &[(u32, &Buffer)]| {
            let pipeline = kernel(gpu, SOURCE, name, Some("WAVE_SCAN"));
            let group = bind(gpu, &pipeline, inputs);
            [
                (
                    live.kernels.scan[index].clone(),
                    p.groups[index + 1].clone(),
                ),
                (pipeline, group),
            ]
        };
        Self {
            local: pair(
                0,
                "wave_scan",
                &[
                    (4, &p.cursors),
                    (5, &p.headers),
                    (6, &p.sums),
                    (7, &p.status),
                ],
            ),
            totals: pair(
                1,
                "wave_totals",
                &[(6, &p.sums), (7, &p.status), (8, &p.ids)],
            ),
        }
    }

    pub(crate) fn select(&self, live: &mut Live, path: usize) {
        let scan = &mut live.kernels.scan;
        let groups = &mut live.page.groups;
        (scan[0], groups[1]) = self.local[path & 1].clone();
        (scan[1], groups[2]) = self.totals[path >> 1].clone();
    }
}

// Exercise the actual page capacity and all three passes without scatter.
// Synthetic counts deliberately overflow within a wave, across waves,
// across blocks and (on large pages) between chunks of block totals.
pub(crate) fn verify_scan(gpu: &RenderResources, live: &Live) {
    let p = &live.page;
    let n = usize::try_from(p.cursors.size() / 4).unwrap();
    let blocks = UVec3::new(u32::try_from(n).unwrap().div_ceil(BLOCK), 1, 1);
    let run = |counts: &[u32], status| {
        let mut encoder = gpu.0.create_command_encoder(&default());
        gpu.1
            .write_buffer(&p.cursors, 0, bytemuck::cast_slice(counts));
        encoder.clear_buffer(&p.status, 0, None);
        let passes = if p.local_offsets { 2 } else { 3 };
        for (i, dims) in [blocks, UVec3::ONE, blocks]
            .into_iter()
            .take(passes)
            .enumerate()
        {
            dispatch(&mut encoder, &live.kernels.scan[i], &p.groups[i + 1], dims);
        }
        gpu.1.submit([encoder.finish()]);
        assert_eq!(words(gpu, &p.status), [status]);
        assert!(words(gpu, &p.cursors).iter().all(|&v| v == 0));
        if status == 0 {
            let mut offset = 0;
            let headers = p.absolute_headers(gpu);
            assert_eq!(headers.len(), 2 * counts.len());
            for (&count, &[start, len]) in counts.iter().zip(headers.as_chunks::<2>().0) {
                assert_eq!((start, len), (offset, count));
                offset += count;
            }
        }
    };
    let mut counts = vec![0; n];
    run(&counts, 0);
    let capacity = u32::try_from(p.ids.size() / 4).unwrap();
    counts[n - 1] = capacity;
    run(&counts, 0);
    counts[n - 1] += 1;
    run(&counts, 2);
    for index in [1, 32, 256, 8192].into_iter().filter(|&i| i < n) {
        counts.fill(0);
        counts[0] = u32::MAX;
        counts[index] = 1;
        run(&counts, 1);
    }
    eprintln!("checked_scan,{n},{capacity}");
}

#[test]
fn wave_scan_bindings_match_the_portable_passes() {
    let module = validate(SOURCE, Some("WAVE_SCAN")).unwrap();
    assert_eq!(kernel_bindings(&module, "wave_scan"), [4, 5, 6, 7]);
    assert_eq!(kernel_bindings(&module, "wave_totals"), [6, 7, 8]);
}
