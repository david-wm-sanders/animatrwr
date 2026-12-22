//! Untimed copies preserve each tile before the next clear. Compare the
//! complete ordered mesh input as well as the blended MSAA samples.
use super::*;
use overdraw::records::{Pixel, snapshot};

type Hits = Vec<Vec<(u32, u32)>>;

fn index(x: u32, y: u32, lane: u32) -> usize {
    ((y * SIZE + x) * 4 + lane) as usize
}

struct Oracle {
    resolved: Vec<Pixel>,
    hits: Hits,
    raw: Vec<Pixel>,
    image: Vec<Pixel>,
}

fn reference(trial: &Tiled, inputs: &Inputs) -> Oracle {
    let world = trial.view.world;
    let work = trial.work(trial.grid.nodes, trial.candidate);
    let (count, img) = snapshot(trial, inputs, &work);
    let heads = read::<u32>(world, &work.lists.0, work.lists.0.size());
    let nodes = read::<Node>(world, &work.lists.1, count as u64 * 32);
    let mut hits = vec![Vec::new(); trial.grid.samples];
    for (dst, &head) in hits.iter_mut().zip(&heads[1..]) {
        let mut link = head;
        while link != 0 {
            let n = nodes[(link - 1) as usize];
            dst.push((n.depth.to_bits(), n.key));
            link = n.next;
        }
        dst.sort_unstable();
    }
    assert_eq!(hits.iter().map(Vec::len).sum::<usize>(), count);
    let raw = read::<Pixel>(world, &work.output, trial.grid.bytes);
    Oracle {
        resolved: trial.blend.scene.as_ref().unwrap().read_pixels(&trial.view),
        hits,
        raw,
        image: img,
    }
}

fn decode(batch: &Batch, plan: &Plan, words: &[u32], expected: &Hits) -> (usize, [usize; 4]) {
    let lanes = batch.layout.lanes();
    let count = (batch.side * batch.side * lanes) as usize;
    let hw = usize::try_from(batch.heads.size()).unwrap() / 4;
    let stride = batch.layout.stride() as usize / 4;
    let size = hw + usize::try_from(batch.nodes.size()).unwrap() / 4;
    let mut spilled = 0;
    let mut hist = [0; 4];
    for (tile, data) in plan.tiles.iter().zip(words.chunks_exact(size)) {
        let (header, payload) = data.split_at(hw);
        let capacity = header[0] as usize;
        let mut seen = vec![false; capacity];
        let mut excess = 0;
        for pixel in 0..batch.side * batch.side {
            let x = tile.x + pixel % batch.side;
            let y = tile.y + pixel / batch.side;
            let mut hits: [Vec<_>; 4] = default();
            for h in 0..lanes {
                let offset = (pixel * lanes + h) as usize;
                let mut link = header[5 + offset];
                let mut visited = 0;
                while link != 0 {
                    let i = link as usize - 1;
                    assert!(!std::mem::replace(&mut seen[i], true));
                    excess += usize::from(i >= count * BASE as usize);
                    let row = &payload[i * stride..];
                    let (depth, key, next, mask) = match batch.layout {
                        Layout::Samples => (row[4], row[5], row[6], 1 << h),
                        Layout::Masks => (row[0], row[1], row[2] & 0x0fff_ffff, row[2] >> 28),
                    };
                    assert!((1..16).contains(&mask));
                    hist[mask.count_ones() as usize - 1] += 1;
                    for (n, values) in hits.iter_mut().enumerate() {
                        if mask & (1 << n) != 0 {
                            values.push((depth, key));
                        }
                    }
                    visited += 1;
                    link = next;
                }
                assert_eq!(visited, header[5 + count + offset]);
            }
            for (lane, values) in (0..4).zip(&mut hits) {
                values.sort_unstable();
                assert_eq!(
                    *values,
                    expected[index(x, y, lane)],
                    "pixel {x} {y} lane {lane}"
                );
            }
        }
        assert_eq!(excess, header[hw - 2] as usize);
        spilled += excess;
    }
    (spilled, hist)
}

fn check(
    trial: &Tiled,
    batch: &Batch,
    panes: &[Pane],
    inputs: &Inputs,
    oracle: &Oracle,
    fail: bool,
) {
    let world = trial.view.world;
    let plan = batch.prepare(trial, panes, inputs, BASE);
    let mut encoder = world
        .resource::<RenderDevice>()
        .create_command_encoder(&default());
    let audit = trial
        .view
        .mesh
        .storage(plan.tiles.len() as u64 * (batch.heads.size() + batch.nodes.size()));
    batch.record(trial, &mut encoder, &plan, Some(&audit));
    let image = trial.blend.inspect(&mut encoder, &trial.view, trial.grid);
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let pixels = read::<Pixel>(world, &image, trial.grid.bytes);
    let log = read::<u32>(world, &audit, audit.size());
    // Each snapshot stores the header first, followed by the node pool.
    // Only the last header word is sticky. Unused pool slots may be stale.
    let hw = usize::try_from(batch.heads.size() / 4).unwrap();
    let stride = hw + usize::try_from(batch.nodes.size() / 4).unwrap();
    assert_eq!(log.len(), plan.tiles.len() * stride);
    let mut rejected = false;
    for (tile, data) in plan.tiles.iter().zip(log.chunks_exact(stride)) {
        if fail && tile.x == 128 && tile.y == 128 {
            let available = data[0] - batch.side * batch.side * batch.layout.lanes() * BASE;
            assert_eq!(data[hw - 2], available + 1);
            rejected = true;
        }
        assert_eq!(
            data[hw - 1],
            u32::from(rejected),
            "tile {},{}",
            tile.x,
            tile.y
        );
    }
    assert_eq!(rejected, fail);
    if fail {
        assert!(pixels.iter().all(|p| *p == [0; 4]));
        assert!(
            read::<Pixel>(world, &batch.output, trial.grid.bytes)
                .iter()
                .all(|p| p[3] == half::f16::NEG_ONE.to_bits())
        );
        assert!(
            trial
                .blend
                .scene
                .as_ref()
                .unwrap()
                .read_pixels(&trial.view)
                .iter()
                .all(|p| *p == [0; 4])
        );
        return;
    }
    let (spill, hist) = decode(batch, &plan, &log, &oracle.hits);
    let raw = read::<Pixel>(world, &batch.output, trial.grid.bytes);
    let resolved = trial.blend.scene.as_ref().unwrap().read_pixels(&trial.view);
    for (label, result, expected) in [
        ("raw overlay", &raw, &oracle.raw),
        ("blend", &pixels, &oracle.image),
        ("raw to blended", &raw, &pixels),
        ("hardware resolve", &resolved, &oracle.resolved),
    ] {
        assert_eq!(result.len(), expected.len());
        if let Some(i) = result.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "{label} differs at {i}. Got {:?}, expected {:?}",
                result[i], expected[i]
            );
        }
    }
    let hash = blake3::hash(bytemuck::cast_slice(&resolved));
    eprintln!(
        "batch,{:?},{},{spill},{hist:?},{hash}",
        batch.layout, batch.side
    );
}

pub(super) fn run(trial: &Tiled, mid: f32, completed: &mut impl FnMut()) {
    for side in [8, 16] {
        for layout in [Layout::Samples, Layout::Masks] {
            let mut batch = Batch::new(trial, side, layout);
            for tilted in [false, true] {
                if tilted && matches!(layout, Layout::Masks) {
                    continue;
                }
                let panes = layers(mid, tilted);
                let mut inputs = trial.prepare(&scene(&panes), true);
                let oracle = reference(trial, &inputs);
                for _ in 0..2 {
                    check(trial, &batch, &panes, &inputs, &oracle, false);
                    completed();
                    inputs.order.reverse();
                }
            }
            for depth in [4, 5, 8, 9, 33] {
                // Only lane zero of (128,128) is covered. A different tile
                // succeeds first, and later tiles must preserve any failure.
                let mut panes = vec![Pane::new(
                    Rect::new(97., 113., 98., 114.),
                    [mid; 2],
                    Vec4::ONE,
                )];
                for i in 0..depth {
                    let colour = [Vec3::X, Vec3::Y, Vec3::Z][i % 3];
                    panes.push(Pane::new(
                        Rect::new(128.25, 128., 128.5, 128.25),
                        [mid; 2],
                        colour.extend(0.5),
                    ));
                }
                let mut inputs = trial.prepare(&scene(&panes), true);
                let oracle = reference(trial, &inputs);
                assert_eq!(oracle.hits[index(128, 128, 0)].len(), depth);
                inputs.order.reverse();
                let primary = side * side * layout.lanes() * BASE;
                for fail in [true, false] {
                    let capacity = primary + u32::try_from(depth).unwrap() - 1 - u32::from(fail);
                    batch.nodes = trial
                        .view
                        .mesh
                        .storage(u64::from(capacity * layout.stride()));
                    check(trial, &batch, &panes, &inputs, &oracle, fail);
                    completed();
                }
            }
        }
    }
}
