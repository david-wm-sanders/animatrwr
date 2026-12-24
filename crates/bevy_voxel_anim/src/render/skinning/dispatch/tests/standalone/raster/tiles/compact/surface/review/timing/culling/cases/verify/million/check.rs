//! Validate every projected footprint and the total list length outside
//! timing. Independently resolve all four samples of one pixel per tile
//! from the original rank stream, without consulting the GPU winners.
use super::*;
use crate::point_pool::tests::read_range;

use scale::atlas::live::work::{LOCATIONS, Work};
type Sample = [u32; 3]; // depth, tie breaker, straight RGBA8

fn reference(mut layers: Vec<Sample>) -> Vec4 {
    layers.sort_unstable();
    layers
        .into_iter()
        .fold(Vec4::ZERO, |back, [_, actor, rgba]| {
            let color = Vec4::from_array(rgba.to_le_bytes().map(f32::from)) / 255.;
            let alpha = color.w * if actor % 2 == 0 { 0.6 } else { 0.8 };
            color.truncate().extend(1.) * alpha + (1. - alpha) * back
        })
}

// Sample the centre pixel of each screen tile. Resolve each actor before
// sorting the layers, even when a later page overlaps the same screen tile.
pub(super) struct Oracle {
    size: UVec2,
    layers: Vec<Vec<Sample>>,
    coverage: preflight::Coverage,
    widths: [[u32; 2]; 2],
    refs: u64,
    work: Option<Work>,
}

impl Oracle {
    pub(super) fn new(size: UVec2) -> Self {
        assert_eq!(size % SIDE, UVec2::ZERO);
        let tiles = (size / SIDE).element_product() as usize;
        Self {
            size,
            coverage: preflight::Coverage::new(size),
            layers: vec![Vec::new(); tiles * 4],
            widths: [[u32::MAX, 0]; 2],
            refs: 0,
            work: None,
        }
    }

    pub(super) fn with_work(mut self) -> Self {
        self.work = Some(Work::default());
        self
    }

    pub(super) fn page(
        &mut self,
        gpu: &RenderResources,
        records: &Buffer,
        jobs: &[[u32; 4]],
        first: usize,
        live: &Live,
    ) {
        let refs = live.validate(gpu);
        let stride = self.size.x / SIDE;
        let layers = &mut self.layers;
        let mut best = vec![[0u32; 3]; layers.len()];
        let mut touched = Vec::new();
        let mut total = 0;
        // Two 24-byte records per point. Half a million points fit in a
        // single validation transfer, including both layers.

        let mut offset = 0;
        let mut bytes = Vec::new();
        while offset < records.size() {
            let n = (records.size() - offset).min(24_000_000);
            bytes.extend(read_range(gpu, records, offset, n));
            offset += n;
        }
        let records = bytes.as_chunks::<24>().0;
        if let Some(work) = &mut self.work {
            work.live(gpu, live, records, refs);
        }
        for (actor, &[_, start, count, _]) in jobs.iter().enumerate() {
            let mut lo = self.size;
            let mut hi = UVec2::ZERO;
            for (rank, record) in records[(2 * start) as usize..(2 * (start + count)) as usize]
                .iter()
                .enumerate()
            {
                let [x, y, right, bottom, z, rgba] =
                    bytemuck::pod_read_unaligned::<[u32; 6]>(record);
                assert!(
                    x < right
                        && y < bottom
                        && right <= self.size.x * 256
                        && bottom <= self.size.y * 256
                );
                // Projection emits two consecutive blocks per actor.
                let layer = rank / count as usize;
                if layer == 1 {
                    let min = UVec2::new(x, y);
                    let max = UVec2::new(right, bottom);
                    self.coverage.square(min, max);
                    lo = lo.min(min / 256);
                    hi = hi.max(max.map(|v| v.div_ceil(256)));
                }
                let width = &mut self.widths[layer];
                width[0] = width[0].min((right - x).min(bottom - y));
                width[1] = width[1].max((right - x).max(bottom - y));
                assert!(width[1] <= SIDE * 256);
                let unit = SIDE * 256;
                for row in y / unit..=(bottom - 1) / unit {
                    for col in x / unit..=(right - 1) / unit {
                        total += 1;
                        let tile = (row * stride + col) as usize;
                        for (lane, (u, v)) in LOCATIONS.iter().enumerate() {
                            let px = col * unit + 4 * 256 + u;
                            let py = row * unit + 4 * 256 + v;
                            if (x..right).contains(&px) && (y..bottom).contains(&py) {
                                let i = tile * 4 + lane;
                                if best[i][1] == 0 {
                                    touched.push(i);
                                }
                                best[i] = best[i].max([z, u32::try_from(rank + 1).unwrap(), rgba]);
                            }
                        }
                    }
                }
            }
            self.coverage
                .finish_actor(bevy::math::URect { min: lo, max: hi });
            for i in touched.drain(..) {
                let [z, _, rgba] = std::mem::take(&mut best[i]);
                layers[i].push([z, u32::try_from(first + actor).unwrap(), rgba]);
            }
        }

        assert_eq!(total, refs);
        self.refs += u64::from(refs);
    }
}

pub(super) fn image(
    gpu: &RenderResources,
    output: &Buffer,
    size: UVec2,
    step: usize,
    mut oracle: Option<Oracle>,
) -> usize {
    let mut overlap = 0;
    let mut covered = 0;
    let mut lit = 0;
    let mut hash = blake3::Hasher::new();
    let stride = (size.x / SIDE) as usize;
    let row = u64::from(size.x) * 16;
    let capture = if step == 0 {
        std::env::var_os("RWR_SCALE_CAPTURE")
    } else {
        None
    };
    let mut file = capture.map(|path| std::fs::File::create(path).unwrap());
    // Eight rows per tile. Limit readback staging to 32 MiB at every tier.
    let rows = ((32 << 20) / row) / 8 * 8;
    let mut y = 0;
    while y < u64::from(size.y) {
        let n = rows.min(u64::from(size.y) - y);
        let image = read_range(gpu, output, y * row, n * row);
        hash.update(&image);
        if let Some(target) = &mut file {
            std::io::Write::write_all(target, &image).unwrap();
        }
        if let Some(audit) = &mut oracle {
            let start = usize::try_from(y / 8).unwrap() * stride;
            let end = start + usize::try_from(n / 8).unwrap() * stride;
            for (tile, pixel) in audit.layers[start * 4..end * 4]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let mut expected = Vec4::ZERO;
                for lane in pixel {
                    overlap += usize::from(lane.len() > 1);
                    covered += usize::from(!lane.is_empty());
                    expected += reference(std::mem::take(lane)) * 0.25;
                }
                let index =
                    ((tile / stride * 8 + 4) * size.x as usize + tile % stride * 8 + 4) * 16;
                let actual = bytemuck::pod_read_unaligned::<Vec4>(&image[index..index + 16]);
                assert!(
                    expected.abs_diff_eq(actual, 1e-6),
                    "tile {}, {expected:?} vs {actual:?}",
                    tile + start
                );
                lit += usize::from(actual.w > 0.);
            }
        }
        y += n;
    }
    if let Some(audit) = oracle {
        assert!(lit > 0);
        let [union, multiple] = audit.coverage.totals();
        eprintln!(
            "samples,{step},{union},{multiple},{}",
            size.element_product() * 4
        );
        assert!(union > 0 && union >= multiple);
        if let Some(work) = audit.work {
            // 8C is disjoint except for its single overlapping actor pair.
            assert_eq!(
                work.report(step, audit.refs),
                u64::from(union) + u64::from(multiple)
            );
        }
        let [[m0, m1], [o0, o1]] = audit.widths;
        eprintln!(
            "verified,{step},{},{},{lit},{overlap}",
            audit.refs,
            m1.max(o1)
        );
        eprintln!(
            "coverage,{step},{m0},{m1},{o0},{o1},{covered},{overlap},{}",
            audit.layers.len()
        );
    }
    eprintln!("image,{step},{}", hash.finalize());
    overlap
}

pub(super) fn verify(run: &Run, gpu: &RenderResources, case: &Case, step: usize) {
    let mut oracle = Oracle::new(HD);
    oracle.page(
        gpu,
        &run.scratch.records[0],
        &case.fixture.jobs,
        0,
        &run.live,
    );
    let overlap = image(gpu, &run.live.output, HD, step, Some(oracle));
    assert_eq!(overlap > 0, case.overlap);
}
