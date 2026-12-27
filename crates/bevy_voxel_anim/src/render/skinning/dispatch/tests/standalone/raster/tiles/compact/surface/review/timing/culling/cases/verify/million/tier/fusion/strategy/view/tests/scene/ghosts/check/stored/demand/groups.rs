//! Untimed work for the four sample groups over pixels [128,136)².
//! The first 64 vec4s retain the F.3 centre trace. Each invocation then
//! has five counter/mask rows and room for all 35 sorted contributions.
pub(super) const RECORD: usize = 5 + 35;

#[derive(Default)]
struct Work {
    candidates: u32,
    fill_candidates: u32,
    filled: u32,
    used: [u32; 8],
    hits: u32,
    misses: u32,
    neighbour_hits: u32,
    neighbour_misses: u32,
    meshes: u32,
    scans: u32,
    shallow: u32,
    deep: u32,
}

impl Work {
    fn add(&mut self, record: &[[u32; 4]; RECORD], expected: Option<usize>) {
        let [tests, selections, reads, meshes] = record[0];
        let [hits, neighbours, filled, fill_tests] = record[1];
        let [visited, scans, shaded, complete] = record[4];
        assert_eq!(complete, 1, "missing sample invocation");
        assert!(shaded <= 35);
        if let Some(n) = expected {
            assert_eq!(usize::try_from(shaded).unwrap(), n);
        }
        let end = 5 + usize::try_from(shaded).unwrap();
        assert!(record[5..end].windows(2).all(|p| p[0][..2] < p[1][..2]));
        assert_eq!(scans, if shaded > 8 { shaded.div_ceil(8) } else { 0 });
        assert_eq!(visited, shaded.min(9) + scans * shaded);
        assert!(hits <= selections && neighbours <= reads && fill_tests <= tests);
        self.candidates += tests;
        self.fill_candidates += fill_tests;
        self.filled += filled;
        self.hits += hits;
        self.misses += selections - hits;
        self.neighbour_hits += neighbours;
        self.neighbour_misses += reads - neighbours;
        self.meshes += meshes;
        self.scans += scans;
        self.shallow += u32::from(scans == 0);
        self.deep += u32::from(scans > 0);
        for (word, reads) in self.used.iter_mut().zip(record[2..4].iter().flatten()) {
            *word |= reads;
        }
    }

    fn report(&self, lane: usize, cached: bool) {
        assert_eq!(
            self.filled,
            if cached && self.hits + self.misses > 0 {
                256
            } else {
                0
            }
        );
        assert_eq!(self.shallow + self.deep, 64);
        if self.filled == 0 {
            assert_eq!(
                (self.hits, self.neighbour_hits, self.fill_candidates),
                (0, 0, 0)
            );
        } else {
            assert!(self.hits >= 64);
        }
        // Count unique shared reads, independently of private centre reuse.
        let used = self.used.iter().map(|bits| bits.count_ones()).sum::<u32>();
        eprintln!(
            "group_work,{lane},{},{},{},{},{},{},{},{},{},{},{},{}",
            self.candidates,
            self.fill_candidates,
            self.filled,
            self.filled - used,
            self.hits,
            self.misses,
            self.neighbour_hits,
            self.neighbour_misses,
            self.meshes,
            self.scans,
            self.shallow,
            self.deep,
        );
    }
}

// The group starts at the image centre. Only its upper-left 4 x 4
// pixels are inside an 8 px pane, while a 32 px pane covers all 64.
fn stack_depth(pixel: usize, clouds: usize, panes: usize, side: usize) -> usize {
    if pixel % 8 < side / 2 && pixel / 8 < side / 2 {
        clouds + panes
    } else {
        clouds
    }
}

#[test]
fn pane_coverage_controls_the_replay_threshold() {
    let replayed = |side| (0..64).filter(|&i| stack_depth(i, 2, 7, side) > 8).count();
    assert_eq!(replayed(8), 16);
    assert_eq!(replayed(32), 64);
    assert_eq!(stack_depth(4, 2, 7, 8), 2);
    assert_eq!(stack_depth(32, 2, 7, 8), 2);
}

// A split requires both shallow and replayed pixels within one sample group.
pub(super) fn report(
    trace: &[[u32; 4]],
    cached: bool,
    stack: Option<(usize, usize, usize)>,
) -> bool {
    assert_eq!(trace.len(), 64 + 4 * 64 * RECORD);
    let mut split = false;
    for (lane, chunk) in trace[64..]
        .as_chunks::<{ 64 * RECORD }>()
        .0
        .iter()
        .enumerate()
    {
        let mut work = Work::default();
        for (i, record) in chunk.as_chunks::<RECORD>().0.iter().enumerate() {
            let expected = stack.map(|(clouds, panes, side)| stack_depth(i, clouds, panes, side));
            work.add(record, expected);
        }
        work.report(lane, cached);
        if work.deep > 0 && work.shallow > 0 {
            if cached {
                assert!(work.hits > 0 && work.misses > 0);
                assert!(work.neighbour_hits > 0 && work.neighbour_misses > 0);
            }
            split = true;
        }
    }
    split
}

pub(super) fn order_hash(trace: &[[u32; 4]]) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    for record in trace[64..].as_chunks::<RECORD>().0 {
        // Include visit and replay counts, draw order, depth bits and
        // linear half colours. Exclude implementation-specific cache work.
        hasher.update(bytemuck::cast_slice(&record[4..]));
    }
    hasher.finalize()
}
