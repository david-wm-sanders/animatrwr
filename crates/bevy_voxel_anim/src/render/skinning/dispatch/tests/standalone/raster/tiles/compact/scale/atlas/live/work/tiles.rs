//! 8D.4a. Replay a subdivision on the CPU after checking the GPU scatter.
//! Keep each actor's 8 px aligned allocation and the contour grid fixed.
//! The four children partition their parent, including empty padding.
use super::*;

const CHILD: u32 = SIDE / 2;
const THREAD_COUNT: u64 = 64;

#[derive(Default)]
struct Footprints {
    widths: Histogram,
    pixels: u64,
    covered: u64,
    points: u64,
}

impl Footprints {
    // Coordinates are unsigned 1/256 px and the upper edge is exclusive.
    fn add(&mut self, record: [u32; 6], region: &Region, children: &mut [u32]) {
        let [x, y, right, bottom, _, _] = record;
        if right <= x || bottom <= y {
            return;
        }
        self.points += 1;
        self.widths.add((right - x) as usize, 1);
        self.pixels +=
            u64::from(right.div_ceil(256) - x / 256) * u64::from(bottom.div_ceil(256) - y / 256);
        for (sx, sy) in LOCATIONS {
            let before = |edge: u32, sample| u64::from(edge.saturating_sub(sample).div_ceil(256));
            self.covered +=
                (before(right, sx) - before(x, sx)) * (before(bottom, sy) - before(y, sy));
        }
        let origin = region.origin * 2;
        let unit = CHILD * 256;
        for row in y / unit..bottom.div_ceil(unit) {
            let base = (row - origin.y) * region.extent.x * 2;
            for col in x / unit..right.div_ceil(unit) {
                children[(base + col - origin.x) as usize] += 1;
            }
        }
    }
}

#[derive(Default)]
struct Lists {
    lengths: Histogram,
    tiles: u64,
    refs: u64,
    rounds: u64,
}

impl Lists {
    fn add(&mut self, count: u32) {
        self.lengths.add(count as usize, 1);
        self.tiles += 1;
        self.refs += u64::from(count);
        self.rounds += u64::from(count).div_ceil(THREAD_COUNT);
    }

    fn report(&self, side: u32, dispatch: u64) {
        let h = &self.lengths;
        let empty = h.0[0];
        let rounds = self.rounds;
        let idle = rounds * THREAD_COUNT - self.refs;
        eprintln!(
            "tile_lists,{side},{},{},{},{},{},{},{},{rounds},{idle},{}",
            self.tiles,
            empty,
            self.refs,
            h.quantile(50),
            h.quantile(95),
            h.quantile(100),
            dispatch - self.tiles,
            self.tiles.div_ceil(u64::from(BLOCK))
        );
    }
}

pub(super) fn report(layout: &Layout, input: &Inputs) {
    assert_eq!(layout.style.layers(), 1);
    let mut footprints = Footprints::default();
    let mut parent = Lists::default();
    let mut child = Lists::default();
    let mut counts = Vec::new();
    for region in &layout.regions {
        let tiles = region.extent.element_product();
        counts.clear();
        counts.resize(tiles as usize * 4, 0);
        for rank in region.first..region.first + region.count {
            footprints.add(
                bytemuck::pod_read_unaligned(&input.records[rank as usize]),
                region,
                &mut counts,
            );
        }
        for &n in &counts {
            child.add(n);
        }
        for tile in region.base..region.base + tiles {
            parent.add(input.headers[tile as usize][1]);
        }
    }
    let dispatch =
        u64::from(layout.shade.x) * u64::from(layout.shade.y) * u64::from(layout.shade.z / 4);
    assert_eq!(parent.refs, input.ids.len() as u64);
    assert!((parent.refs..=4 * parent.refs).contains(&child.refs));
    let w = &footprints.widths;
    eprintln!(
        "tile_footprints,{},{},{},{},{},{}",
        footprints.points,
        w.quantile(50),
        w.quantile(95),
        w.quantile(100),
        footprints.pixels,
        footprints.covered
    );
    parent.report(SIDE, dispatch);
    child.report(CHILD, dispatch * 4);
}

#[test]
fn subdivision_respects_edges_and_actor_origin() {
    let region = Region {
        origin: UVec2::new(2, 1),
        extent: UVec2::ONE,
        base: 0,
        first: 0,
        count: 3,
        actor: 1,
    };
    let mut counts = [0; 4];
    let mut f = Footprints::default();
    let x = 20 * 256;
    let y = 12 * 256;
    f.add([x - 256, y - 256, x, y, 0, 0], &region, &mut counts);
    f.add([x - 1, y - 1, x + 1, y + 1, 0, 0], &region, &mut counts);
    f.add([x + 96, y + 32, x + 97, y + 33, 0, 0], &region, &mut counts);
    assert_eq!(counts, [2, 1, 1, 2]);
    assert_eq!((f.points, f.pixels, f.covered), (3, 6, 5));
}

#[test]
fn only_nonempty_lists_occupy_candidate_rounds() {
    let mut lists = Lists::default();
    for count in [0, 1, 64, 65] {
        lists.add(count);
    }
    assert_eq!((lists.tiles, lists.refs, lists.rounds), (4, 130, 4));
    assert_eq!(lists.lengths.quantile(50), 1);
}

// Keep the 8 px sample and contour oracle independent of the bin size.
// Only merge after every individual child list has passed verify_scatter.
// A single rank touching multiple children then replays once per parent.
pub(super) fn merge_children(layout: &Layout, input: &Inputs) -> (Vec<[u32; 2]>, Vec<u32>) {
    let mut headers = Vec::new();
    let mut ids = Vec::new();
    let mut ranks = Vec::new();
    for row in &layout.regions {
        let stride = row.extent.x * 2;
        for y in 0..row.extent.y {
            for x in 0..row.extent.x {
                let first = 4 * row.base + y * 2 * stride + 2 * x;
                ranks.clear();
                for i in [first, first + 1, first + stride, first + stride + 1] {
                    let [start, n] = input.headers[i as usize];
                    ranks.extend_from_slice(&input.ids[start as usize..(start + n) as usize]);
                }
                ranks.sort_unstable();
                ranks.dedup();
                headers.push([
                    u32::try_from(ids.len()).unwrap(),
                    u32::try_from(ranks.len()).unwrap(),
                ]);
                ids.extend_from_slice(&ranks);
            }
        }
    }
    (headers, ids)
}
