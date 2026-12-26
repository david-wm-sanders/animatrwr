//! Untimed counterfactuals for 8D.5. A logical update is a better key
//! in list order. GPU workgroup atomics may execute in another order.
use super::super::ordering::Order;
use super::*;

#[derive(Default)]
struct Stats {
    lists: u64,
    refs: u64,
    neighbours: u64,
    local: u64,
    layer: Layer,
    exits: u64,
    skipped: u64,
    tests: u64,
    avoided: u64,
}

fn settled(samples: &Samples, nearest_remaining: u32) -> bool {
    // A single hole or equal depth can still change ownership.
    samples
        .best
        .iter()
        .all(|&[z, id]| id != 0 && z > nearest_remaining)
}

fn record(input: &Inputs, rank: u32) -> [u32; 6] {
    bytemuck::pod_read_unaligned(&input.records[rank as usize])
}

fn pixel_tests([x, y, right, bottom, ..]: [u32; 6], origin: UVec2) -> u64 {
    let extent =
        |a: u32, b: u32, o: u32| b.div_ceil(256).min(o + SIDE).saturating_sub(o.max(a / 256));
    u64::from(extent(x, right, origin.x) * extent(y, bottom, origin.y) * 4)
}

impl Stats {
    fn tile(
        &mut self,
        input: &Inputs,
        origin: UVec2,
        first: u32,
        ids: &[u32],
        bounds: Option<&[u32]>,
    ) {
        self.lists += 1;
        self.refs += ids.len() as u64;
        self.neighbours += (ids.len() - 1) as u64;
        let group = |id| (id - first) / THREADS;
        self.local += ids
            .windows(2)
            .filter(|p| group(p[0]) == group(p[1]))
            .count() as u64;

        let depth = |id| record(input, id)[4];
        let span = ids.len().div_ceil(4).max(64);
        let mut maxima = [0; 4];
        let mut far = u32::MAX;
        for (i, &id) in ids.iter().enumerate() {
            let z = depth(id);
            far = far.min(z);
            maxima[i / span] = maxima[i / span].max(z);
        }
        if let Some(words) = bounds {
            for i in (0..ids.len()).step_by(span) {
                assert_eq!(words[i], maxima[i / span]);
            }
        }
        for i in (0..3).rev() {
            maxima[i] = maxima[i].max(maxima[i + 1]);
        }
        let near = maxima[0];
        let width = (near - far) / 4 + 1;
        let mut samples = Samples::default();
        let mut bucket = 0;
        let mut done = false;
        for (i, &id) in ids.iter().enumerate() {
            let point = record(input, id);
            // A batch stores its exact maximum. For a bucket only its
            // upper edge is needed. Do not peek at the final winners.
            let remaining = if bounds.is_some() {
                (i % span == 0).then(|| maxima[i / span])
            } else {
                let next = (near - point[4]) / width;
                assert!(next >= bucket && next < 4);
                let changed = next != bucket;
                bucket = next;
                changed.then(|| near - next * width)
            };
            if !done && remaining.is_some_and(|z| settled(&samples, z)) {
                done = true;
                self.exits += 1;
                self.skipped += (ids.len() - i) as u64;
            }
            let tests = pixel_tests(point, origin);
            self.tests += tests;
            let before = self.layer.updates;
            samples.visit(origin, point, id - first, &mut self.layer);
            if done {
                self.avoided += tests;
                assert_eq!(before, self.layer.updates);
            }
        }
    }
}

pub(super) fn verify(gpu: &RenderResources, page: &Page, input: &Inputs) {
    if let Some(stats) = &page.rejection_stats {
        match words(gpu, stats).as_slice() {
            [hits, unique, writes, rounds, collisions, mixed] => {
                assert!(unique <= writes && writes <= hits);
                assert!(collisions <= rounds && mixed <= rounds);
                eprintln!("winner_work,{hits},{unique},{writes},{rounds},{collisions},{mixed}");
            }
            [seen, tests, skipped, avoided, extra @ ..] => {
                assert_eq!(*seen as usize, input.ids.len());
                assert!(skipped <= seen && avoided <= tests);
                eprintln!("reject_work,{seen},{tests},{skipped},{avoided}");
                if !extra.is_empty() {
                    let &[tails, exits, saved, errors] = extra else {
                        unreachable!()
                    };
                    assert_eq!(
                        errors, 0,
                        "wave bound or termination disagreed with portable"
                    );
                    assert!(exits <= tails && saved <= *skipped);
                    eprintln!("vote_work,{tails},{exits},{saved}");
                }
            }
            _ => unreachable!(),
        }
    }
    let Some(pass) = &page.ordering else { return };
    assert!(input.opaque.is_none());
    assert_eq!(page.layout.style.layers(), 1);
    let bytes = read_range(gpu, &pass.output, 0, input.ids.len() as u64 * 4);
    let output: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect();
    let ids = match pass.order {
        Order::Original => unreachable!(),
        Order::Copy => {
            assert_eq!(output, input.ids);
            return;
        }
        Order::Near => {
            verify_scatter(
                &page.layout,
                &Inputs {
                    ids: &output,
                    ..*input
                },
                1,
            );
            &output[..]
        }
        Order::Bounds => input.ids,
    };
    let mut stats = Stats::default();
    for row in &page.layout.regions {
        for y in 0..row.extent.y {
            for x in 0..row.extent.x {
                let tile = (row.base + y * row.extent.x + x) as usize;
                let [start, n] = input.headers[tile];
                if n == 0 {
                    continue;
                }
                let range = start as usize..(start + n) as usize;
                let bounds = (pass.order == Order::Bounds).then(|| &output[range.clone()]);
                let origin = (row.origin + UVec2::new(x, y)) * SIDE;
                stats.tile(input, origin, row.first, &ids[range], bounds);
            }
        }
    }
    eprintln!(
        "depth_work,{:?},{},{},{},{},{},{},{},{},{}",
        pass.order,
        stats.lists,
        stats.refs,
        stats.neighbours,
        stats.local,
        stats.layer.updates,
        stats.exits,
        stats.skipped,
        stats.tests,
        stats.avoided
    );
}

#[test]
fn suffix_requires_complete_coverage_and_strict_depth() {
    let mut samples = Samples::default();
    samples.best.fill([11, 1]);
    assert!(settled(&samples, 10));
    assert!(!settled(&samples, 11));
    samples.best[LANES - 1] = [0, 0];
    assert!(!settled(&samples, 0));
}
