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
        for (i, dims) in [blocks, UVec3::ONE, blocks].into_iter().enumerate() {
            dispatch(&mut encoder, &live.kernels.scan[i], &p.groups[i + 1], dims);
        }
        gpu.1.submit([encoder.finish()]);
        assert_eq!(words(gpu, &p.status), [status]);
        assert!(words(gpu, &p.cursors).iter().all(|&v| v == 0));
        if status == 0 {
            let mut offset = 0;
            let headers = words(gpu, &p.headers);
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
