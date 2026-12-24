//! Pilot only. Reconstruct contour work from the list headers, main winners
//! and saved colours already read by the oracle. No timed GPU counters.
use super::*;

#[derive(Default)]
struct Tile {
    candidates: bool,
    main: u8,
    painted: u8,
}

#[derive(Default)]
pub(super) struct Probe(Vec<Tile>);

// Each bit describes one MSAA lane across every pixel of this tile.
fn lanes(words: impl Iterator<Item = u32>) -> u8 {
    words
        .enumerate()
        .fold(0, |mask, (i, word)| mask | (u8::from(word != 0) << (i % 4)))
}

impl Probe {
    pub(super) fn begin(&mut self, headers: &[[u32; 2]], winners: &[[u32; 2]]) {
        self.0.clear();
        let (tiles, tail) = winners.as_chunks::<256>();
        assert!(tail.is_empty() && headers.len() >= tiles.len());
        self.0
            .extend(tiles.iter().zip(headers).map(|(tile, h)| Tile {
                candidates: h[1] != 0,
                main: lanes(tile.iter().map(|key| key[1])),
                painted: 0,
            }));
    }

    pub(super) fn paint(&mut self, tile: u32, bytes: &[u8; 2048]) {
        self.0[tile as usize].painted =
            lanes(bytes.as_chunks::<8>().0.iter().map(|key| u32::from(key[7])));
    }

    // Clip in actor-local tile coordinates. Classify the central 2 x 2
    // separately from the conservative 4 x 4 search area.
    fn classify(&self, r: &Region, start: UVec2) -> [u32; 4] {
        let lo = start.saturating_sub(UVec2::ONE);
        let hi = (start + UVec2::splat(3)).min(r.extent);
        let mut candidates = false;
        let mut main = 0u8;
        let mut painted = 0u8;
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                let tile = &self.0[(r.base + y * r.extent.x + x) as usize];
                candidates |= tile.candidates;
                if (start.x..start.x + 2).contains(&x) && (start.y..start.y + 2).contains(&y) {
                    main |= tile.main;
                    painted |= tile.painted;
                }
            }
        }
        if !candidates {
            assert_eq!(
                main | painted,
                0,
                "skipping a visible block on actor {}",
                r.actor
            );
            return [4, 0, 0, 0];
        }
        let effects = (painted & !main).count_ones();
        let body = main.count_ones();
        [0, 4 - body - effects, effects, body]
    }

    pub(super) fn report(&self, layout: &Layout, gpu: &RenderResources, filter: &contours::Filter) {
        let mut expected = Vec::new();
        let dispatch = layout.shade;
        let issued = u64::from(dispatch.x.div_ceil(2))
            * u64::from(dispatch.y.div_ceil(2))
            * u64::from(dispatch.z);
        let mut counts = [0u64; 4];
        for (index, r) in layout.regions.iter().enumerate() {
            for y in (0..r.extent.y).step_by(2) {
                for x in (0..r.extent.x).step_by(2) {
                    let classes = self.classify(r, UVec2::new(x, y));
                    if filter.active.is_some() && classes[0] == 0 {
                        expected.push([u32::try_from(index).unwrap(), (x / 2) | ((y / 2) << 16)]);
                    }
                    for (total, n) in counts.iter_mut().zip(classes) {
                        *total += u64::from(n);
                    }
                }
            }
        }
        if let Some(list) = &filter.active {
            list.verify(gpu, expected);
        }
        let outside = issued - counts.iter().sum::<u64>();
        let [skip, empty, effects, body] = counts;
        eprintln!("blocks,{issued},{outside},{skip},{empty},{effects},{body}");
    }
}

#[test]
fn odd_edge_clips_to_one_actor_and_counts_each_lane() {
    let r = Region {
        origin: UVec2::splat(4),
        extent: UVec2::splat(3),
        base: 1,
        first: 0,
        count: 1,
        actor: 5,
    };
    let mut probe = Probe((0..11).map(|_| Tile::default()).collect());
    probe.0[0].candidates = true;
    probe.0[10].candidates = true;
    assert_eq!(probe.classify(&r, UVec2::ZERO), [4, 0, 0, 0]);
    // The opposite corner is in the ring but outside the central block.
    probe.0[9].candidates = true;
    probe.0[9].main = 0b0101;
    probe.0[9].painted = 0b1111;
    probe.0[5].painted = 0b0010;
    assert_eq!(probe.classify(&r, UVec2::ZERO), [0, 3, 1, 0]);
    assert_eq!(probe.classify(&r, UVec2::splat(2)), [0, 0, 2, 2]);
    assert_eq!(lanes([0, 5, 0, 0, 0, 2, 1, 0].into_iter()), 6);
}
