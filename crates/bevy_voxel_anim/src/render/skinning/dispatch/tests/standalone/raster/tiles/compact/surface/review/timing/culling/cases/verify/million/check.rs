//! Validate every projected footprint and the total list length outside
//! timing. Independently resolve all four samples of one pixel per tile
//! from the original rank stream, without consulting the GPU winners.
use super::*;
use crate::point_pool::tests::read_range;

const LOCATIONS: [(u32, u32); 4] = [(96, 32), (224, 96), (32, 160), (160, 224)];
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

pub(super) fn verify(run: &Run, gpu: &RenderResources, case: &Case, step: usize) {
    let refs = run.live.validate(gpu);
    let stride = HD.x / SIDE;
    let tiles = (HD / SIDE).element_product() as usize;
    let mut layers = vec![Vec::new(); tiles * 4];
    let mut best = vec![[0u32; 3]; tiles * 4];
    let mut touched = Vec::new();
    let mut total = 0;
    let mut maximum = 0;
    // Two 24-byte records per point. Half a million points fit in a
    // single validation transfer, including both layers.
    let records = &run.scratch.records[0];
    let mut offset = 0;
    let mut bytes = Vec::new();
    while offset < records.size() {
        let n = (records.size() - offset).min(24_000_000);
        bytes.extend(read_range(gpu, records, offset, n));
        offset += n;
    }
    let records = bytes.as_chunks::<24>().0;
    for (actor, &[_, start, count, _]) in case.fixture.jobs.iter().enumerate() {
        for (rank, record) in records[(2 * start) as usize..(2 * (start + count)) as usize]
            .iter()
            .enumerate()
        {
            let [x, y, right, bottom, z, rgba] = bytemuck::pod_read_unaligned::<[u32; 6]>(record);
            assert!(x < right && y < bottom && right <= HD.x * 256 && bottom <= HD.y * 256);
            maximum = maximum.max((right - x).max(bottom - y));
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
        for i in touched.drain(..) {
            let [z, _, rgba] = std::mem::take(&mut best[i]);
            layers[i].push([z, u32::try_from(actor).unwrap(), rgba]);
        }
    }
    assert_eq!(total, refs);
    assert!(maximum <= SIDE * 256);
    let image = read_buffer(gpu, &run.live.output);
    let mut overlap = 0;
    let mut lit = 0;
    for (tile, pixel) in layers.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let mut expected = Vec4::ZERO;
        for lane in pixel {
            overlap += usize::from(lane.len() > 1);
            expected += reference(std::mem::take(lane)) * 0.25;
        }
        let col = tile % stride as usize;
        let row = tile / stride as usize;
        let index = ((row * 8 + 4) * HD.x as usize + col * 8 + 4) * 16;
        let actual = bytemuck::pod_read_unaligned::<Vec4>(&image[index..index + 16]);
        assert!(
            expected.abs_diff_eq(actual, 1e-6),
            "tile {tile}, {expected:?} vs {actual:?}"
        );
        lit += usize::from(actual.w > 0.);
    }
    assert!(lit > 0);
    assert_eq!(overlap > 0, case.overlap);
    eprintln!("verified,{step},{refs},{maximum},{lit},{overlap}");
    eprintln!("image,{step},{}", blake3::hash(&image));
    if step == 0
        && let Some(path) = std::env::var_os("RWR_SCALE_CAPTURE")
    {
        std::fs::write(path, image).unwrap();
    }
}
