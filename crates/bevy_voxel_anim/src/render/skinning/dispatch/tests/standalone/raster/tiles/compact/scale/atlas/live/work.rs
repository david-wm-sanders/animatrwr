//! 8D.1. Replay the submitted tile lists in their actual scatter order
//! during validation. The GPU winner is an oracle, never an input to selection.
mod ordering;
mod tiles;
mod waves;
use super::*;
use crate::point_pool::tests::read_range;

pub(crate) const LOCATIONS: [(u32, u32); 4] = [(96, 32), (224, 96), (32, 160), (160, 224)];
const LANES: usize = SIDE as usize * SIDE as usize * 4;

// 8C's tile-aligned viewports and empty depth are assumed by the
// live caller. Controls supply the exact per-sample opaque depth explicitly.
struct Inputs<'a> {
    records: &'a [[u8; 24]],
    headers: &'a [[u32; 2]],
    ids: &'a [u32],
    winners: &'a [[u32; 2]],
    size: UVec2,
    opaque: Option<&'a [[u32; 4]]>,
}

// Rebuild the exact reference sets from the projected half-open boxes,
// independently of both GPU kernels. Sort a copy of each submitted list
// so the winner replay still sees its original order.
fn verify_scatter(layout: &Layout, input: &Inputs, scale: u32) {
    let side = SIDE / scale;
    let mut offset = 0;
    let mut actual = Vec::new();
    let signals = std::env::var_os("RWR_WAVE_SIGNALS").is_some();
    for row in &layout.regions {
        let region = Region {
            base: row.base * scale * scale,
            extent: row.extent * scale,
            origin: row.origin * scale,
            ..*row
        };
        let mut measured = (0u64, 0u32);
        let mut expected = vec![Vec::new(); region.extent.element_product() as usize];
        for rank in region.first..region.first + region.count * layout.style.layers() {
            let [x, y, right, bottom, _, _]: [u32; 6] =
                bytemuck::pod_read_unaligned(&input.records[rank as usize]);
            if right <= x || bottom <= y {
                continue;
            }
            // Compare the estimate with unclipped projected boxes only.
            if signals && x > 0 && right < layout.size.x * 256 {
                measured.0 += u64::from(right - x);
                measured.1 += 1;
            }
            let first = UVec2::new(x, y) / (256 * side);
            let end = UVec2::new(right, bottom).map(|n| n.div_ceil(256 * side));
            assert!(first.cmpge(region.origin).all());
            assert!(end.cmple(region.origin + region.extent).all());
            for y in first.y..end.y {
                let row = (y - region.origin.y) * region.extent.x;
                for x in first.x..end.x {
                    expected[(row + x - region.origin.x) as usize].push(rank);
                }
            }
        }
        if signals && measured.1 != 0 {
            eprintln!("measured,{},{},{}", region.actor, measured.0, measured.1);
        }
        for (i, ranks) in expected.iter().enumerate() {
            let tile = region.base as usize + i;
            let [start, n] = input.headers[tile];
            assert_eq!(start as usize, offset);
            assert_eq!(n as usize, ranks.len());
            actual.clear();
            actual.extend_from_slice(&input.ids[offset..offset + ranks.len()]);
            actual.sort_unstable();
            assert_eq!(&actual, ranks, "actor {} tile {tile}", region.actor);
            offset += ranks.len();
        }
    }
    assert_eq!(offset, input.ids.len());
}

#[derive(Default)]
struct Layer {
    visits: u64,
    covered: u64,
    opaque: u64,
    updates: u64,
    wins: u64,
}

#[derive(Default)]
struct Histogram(Vec<u64>);

impl Histogram {
    fn add(&mut self, index: usize, n: u64) {
        if index >= self.0.len() {
            self.0.resize(index + 1, 0);
        }
        self.0[index] += n;
    }

    fn quantile(&self, percent: u64) -> usize {
        let mut rank = (self.0.iter().sum::<u64>() * percent).div_ceil(100);
        for (i, &n) in self.0.iter().enumerate() {
            if rank <= n {
                return i;
            }
            rank -= n;
        }
        0
    }
}

#[derive(Default)]
pub(crate) struct Work {
    pub(super) blocks: blocks::Probe,
    layers: [Layer; 2],
    // No sample, behind opaque, self-occluded, main only, outline only, both.
    pub(in super::super) points: [u64; 6],
    group_tiles: u64,
    lists: Histogram,
    pressure: Histogram,
}

impl Work {
    fn merge(&mut self, other: Self) {
        self.group_tiles += other.group_tiles;
        for (a, b) in self.layers.iter_mut().zip(other.layers) {
            a.visits += b.visits;
            a.covered += b.covered;
            a.opaque += b.opaque;
            a.updates += b.updates;
            a.wins += b.wins;
        }
        for (a, b) in self.points.iter_mut().zip(other.points) {
            *a += b;
        }
        for (dst, src) in [
            (&mut self.lists, other.lists),
            (&mut self.pressure, other.pressure),
        ] {
            for (i, n) in src.0.into_iter().enumerate() {
                dst.add(i, n);
            }
        }
    }

    // Keys are local to this actor, so page reuse and shared sources never
    // collapse distinct instances. Only final winners set the two high bits.
    fn actor(&mut self, input: &Inputs, region: &Region) {
        let mut groups = Vec::new();
        let mut flags = vec![0u8; region.count as usize];
        for y in 0..region.extent.y {
            for x in 0..region.extent.x {
                let tile = (region.base + y * region.extent.x + x) as usize;
                let origin = (region.origin + UVec2::new(x, y)) * SIDE;
                let [start, n] = input.headers[tile];
                self.lists.add(n as usize, 1);
                // The binner dispatches 128 consecutive ranks per workgroup.
                // Count distinct source groups writing this actor tile, even
                // when the scatter shuffled their IDs. No assumed wave size.
                groups.clear();
                let mut samples = Samples::default();
                if let Some(opaque) = input.opaque {
                    for (i, pixel) in samples.opaque.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let i = u32::try_from(i).unwrap();
                        let xy = origin + UVec2::new(i % SIDE, i / SIDE);
                        pixel.copy_from_slice(&opaque[(xy.y * input.size.x + xy.x) as usize]);
                    }
                }
                for &rank in &input.ids[start as usize..(start + n) as usize] {
                    let local = rank - region.first;
                    groups.push(local / THREADS);
                    let layer = (local / region.count) as usize;
                    let point = (local % region.count) as usize;
                    let record =
                        bytemuck::pod_read_unaligned::<[u32; 6]>(&input.records[rank as usize]);
                    let seen = samples.visit(origin, record, local, &mut self.layers[layer]);
                    flags[point] |= seen;
                }
                groups.sort_unstable();
                groups.dedup();
                self.group_tiles += groups.len() as u64;
                let winners = &input.winners[tile * LANES..(tile + 1) * LANES];
                for (i, &key) in winners.iter().enumerate() {
                    let [depth, priority] = samples.best[i];
                    let hits = samples.hits[i];
                    if hits > 0 {
                        self.pressure.add(hits as usize, 1);
                    }
                    if priority == 0 {
                        assert_eq!(key, [(-1f32).to_bits(), 0]);
                        continue;
                    }
                    let layer = (priority - 1) / region.count;
                    let point = (priority - 1) % region.count;
                    assert_eq!(key, [depth, 1 + point * 2 + layer]);
                    self.layers[layer as usize].wins += 1;
                    flags[point as usize] |= 4 << layer;
                }
            }
        }
        for state in flags {
            let category = match state {
                0 => 0,
                1 => 1,
                3 => 2,
                7 => 3,
                11 => 4,
                15 => 5,
                _ => panic!("inconsistent coverage bits {state}"),
            };
            self.points[category] += 1;
        }
    }

    pub(in super::super) fn read_page(
        &mut self,
        gpu: &RenderResources,
        page: &Page,
        records: &[[u8; 24]],
        refs: u32,
        opaque: Option<&[[u32; 4]]>,
    ) -> u32 {
        assert_eq!(page.layout.size % SIDE, UVec2::ZERO);
        let headers = page.absolute_headers(gpu);
        // Scan reset the cursors before scatter. Their final values give an
        // independent count from the saved candidates for every tile,
        // including empty tiles and the padded tail of a reused page.
        let scattered = words(gpu, &page.cursors);
        let bins = headers.as_chunks::<2>().0;
        assert_eq!(scattered.len(), bins.len());
        assert!(bins.iter().zip(&scattered).all(|(h, &n)| h[1] == n));
        eprintln!(
            "projected,{},{}",
            blake3::hash(bytemuck::cast_slice(records)),
            blake3::hash(bytemuck::cast_slice(&headers))
        );
        let bytes = read_range(gpu, &page.ids, 0, u64::from(refs) * 4);
        let ids: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_le_bytes)
            .collect();
        let mut winners = Vec::with_capacity(usize::try_from(page.layout.winners / 8).unwrap());
        let mut offset = 0;
        while offset < page.layout.winners {
            let n = (page.layout.winners - offset).min(24_000_000);
            let bytes = read_range(gpu, &page.winners, offset, n);
            winners.extend(
                bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|bytes| bytemuck::pod_read_unaligned::<[u32; 2]>(bytes)),
            );
            offset += n;
        }
        // Hash exact depth bits and ranked IDs in sample order, independently
        // of colour and the order in which the scatter appended its references.
        eprintln!(
            "winner_hash,{}",
            blake3::hash(bytemuck::cast_slice(&winners))
        );
        let input = &Inputs {
            records,
            headers: headers.as_chunks::<2>().0,
            ids: &ids[..refs as usize],
            winners: &winners,
            size: page.layout.size,
            opaque,
        };
        let merged;
        let normalized;
        let input = if page.layout.raster == RasterTiles::Eight {
            input
        } else {
            verify_scatter(&page.layout, input, 2);
            merged = tiles::merge_children(&page.layout, input);
            normalized = Inputs {
                headers: &merged.0,
                ids: &merged.1,
                ..*input
            };
            &normalized
        };
        verify_scatter(&page.layout, input, 1);
        ordering::verify(gpu, page, input);
        if std::env::var_os("RWR_TILE_LENGTHS").is_some() {
            tiles::report_lengths(input);
        }
        if std::env::var_os("RWR_TILE_DEPTH").is_some() {
            tiles::depth_report(&page.layout, input);
        }
        if std::env::var_os("RWR_TILE_COSTS").is_some() {
            tiles::report(&page.layout, input);
        }
        eprintln!("scatter_verified,{},{}", page.layout.regions.len(), refs);
        if let Some(tags) = &page.wave_tags {
            waves::report(page, input, &words(gpu, tags));
        }
        if page.layout.style.filtered() {
            self.blocks.begin(input.headers, input.winners);
        }
        let regions = &page.layout.regions;
        // Bound the replay time between supervisor heartbeats. No GPU calls
        // on the workers, and no per-sample contention on a global counter.
        std::thread::scope(|scope| {
            let handles: Vec<_> = regions
                .chunks(regions.len().div_ceil(8))
                .map(|rows| {
                    scope.spawn(move || {
                        let mut block = Self::default();
                        for region in rows {
                            block.actor(input, region);
                        }
                        block
                    })
                })
                .collect();
            for handle in handles {
                self.merge(handle.join().unwrap());
            }
        });
        u32::try_from(input.ids.len()).unwrap()
    }

    pub(crate) fn live(
        &mut self,
        gpu: &RenderResources,
        live: &Live,
        records: &[[u8; 24]],
        refs: u32,
    ) -> u32 {
        self.read_page(gpu, &live.page, records, refs, None)
    }

    pub(crate) fn report(&self, step: usize, refs: u64) -> u64 {
        let occupied = self.lists.0.iter().skip(1).sum::<u64>();
        assert!(occupied <= self.group_tiles && self.group_tiles <= refs);
        eprintln!(
            "tiles,{step},{occupied},{},{}",
            self.group_tiles,
            refs - self.group_tiles
        );
        let wins = self.layers.iter().map(|l| l.wins).sum::<u64>();
        assert_eq!(
            self.layers.iter().map(|l| l.visits).sum::<u64>(),
            refs * LANES as u64
        );
        for (layer, l) in self.layers.iter().enumerate() {
            assert!(l.wins <= l.updates && l.updates <= l.covered - l.opaque);
            eprintln!(
                "work,{step},{layer},{},{},{},{},{},{}",
                l.visits,
                l.visits - l.covered,
                l.opaque,
                l.covered - l.opaque - l.updates,
                l.updates,
                l.wins
            );
        }
        let [miss, opaque, hidden, main, outline, both] = self.points;
        eprintln!("points,{step},{miss},{opaque},{hidden},{main},{outline},{both}");
        for (label, hist) in [("lists", &self.lists), ("pressure", &self.pressure)] {
            eprintln!(
                "{label},{step},{},{},{},{}",
                hist.0.iter().sum::<u64>(),
                hist.quantile(50),
                hist.quantile(95),
                hist.quantile(100)
            );
        }
        wins
    }
}

struct Samples {
    best: [[u32; 2]; LANES],
    opaque: [u32; LANES],
    hits: [u32; LANES],
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            best: [[0; 2]; LANES],
            opaque: [0; LANES],
            hits: [0; LANES],
        }
    }
}

impl Samples {
    // Equivalent to the shader's half-open 1/256 px test. Charge the whole
    // tile, then enumerate only covered samples, in scatter order per sample.
    fn visit(&mut self, origin: UVec2, record: [u32; 6], rank: u32, layer: &mut Layer) -> u8 {
        let [x, y, right, bottom, z, _] = record;
        layer.visits += LANES as u64;
        let mut seen = 0;
        for (lane, (sx, sy)) in LOCATIONS.into_iter().enumerate() {
            let pixel =
                |p: u32, s: u32, o: u32| ((p + 255 - s) / 256).saturating_sub(o).min(SIDE) as usize;
            let left = pixel(x, sx, origin.x);
            let end = pixel(right, sx, origin.x);
            if left >= end {
                continue;
            }
            for row in pixel(y, sy, origin.y)..pixel(bottom, sy, origin.y) {
                for col in left..end {
                    let i = (row * SIDE as usize + col) * 4 + lane;
                    layer.covered += 1;
                    self.hits[i] += 1;
                    seen |= 1;
                    if z < self.opaque[i] {
                        layer.opaque += 1;
                    } else {
                        seen |= 2;
                        let key = [z, rank + 1];
                        if key > self.best[i] {
                            self.best[i] = key;
                            layer.updates += 1;
                        }
                    }
                }
            }
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_opaque_and_respects_boundaries_and_ties() {
        let mut samples = Samples::default();
        let mut layer = Layer::default();
        samples.opaque[..4].copy_from_slice(&[9, 7, 7, 8]);
        assert_eq!(
            samples.visit(UVec2::ZERO, [96, 32, 97, 33, 8, 0], 0, &mut layer),
            1
        );
        assert_eq!(
            samples.visit(UVec2::ZERO, [0, 0, 32, 256, 8, 0], 1, &mut layer),
            0
        );
        for rank in [3, 2, 4] {
            assert_eq!(
                samples.visit(UVec2::ZERO, [0, 0, 256, 256, 8, 0], rank, &mut layer),
                3
            );
        }
        assert_eq!(samples.best[..4], [[0, 0], [8, 5], [8, 5], [8, 5]]);
        assert_eq!((layer.covered, layer.opaque, layer.updates), (13, 4, 6));
        assert_eq!(layer.visits, 1280);
    }

    #[test]
    fn shared_sources_count_per_actor_and_histograms_sum_above_u32() {
        let mut full = Work::default();
        for _ in 0..2 {
            let mut page = Work::default();
            let mut winners = [[(-1f32).to_bits(), 0]; LANES];
            winners[..4].fill([5, 1]);
            let input = Inputs {
                records: &[bytemuck::cast([0, 0, 256, 256, 5, 0u32])],
                headers: &[[0, 1]],
                ids: &[0],
                winners: &winners,
                size: UVec2::splat(SIDE),
                opaque: None,
            };
            page.actor(
                &input,
                &Region {
                    origin: UVec2::ZERO,
                    extent: UVec2::ONE,
                    base: 0,
                    first: 0,
                    count: 1,
                    actor: 0,
                },
            );
            page.layers[0].visits += 1u64 << 31;
            full.merge(page);
        }
        assert_eq!(full.points, [0, 0, 0, 2, 0, 0]);
        assert_eq!(full.layers[0].visits, (1u64 << 32) + 512);
        assert_eq!(full.lists.quantile(50), 1);
        assert_eq!(full.pressure.0, [0, 8]);
    }
}
