//! Replay the actual per-actor tile lists against measured wave membership.
//! No extra atomics, counters or subgroup instructions in timed pipelines.
use super::*;

#[derive(Default, Debug, PartialEq)]
struct Stats {
    references: u64,
    destinations: u64,
    rounds: u64,
    partitions: u64,
    unanimous_savings: u64,
    // Extra increments avoided by each successive first-writer election.
    marginal_savings: [u64; 4],
    max_savings: u64,
}

// The caller isolates one view, page, pass and actor. Inside that actor
// each leader's local rank names its wave even for a partial workgroup.
#[derive(Clone, Copy)]
struct Visit {
    wave: u32,
    iteration: UVec2,
    tile: u32,
    lane: u32,
}

impl Stats {
    fn actor(&mut self, visits: &mut [Visit]) {
        self.references += visits.len() as u64;
        visits.sort_unstable_by_key(|v| (v.wave, v.tile));
        self.destinations += visits
            .chunk_by(|a, b| (a.wave, a.tile) == (b.wave, b.tile))
            .count() as u64;
        // Compare only lanes at matching row and column offsets in
        // visit_actor's nested loops. A wave-wide union alone overstates
        // savings when adjacent candidates reach a tile on different rounds.
        visits.sort_unstable_by_key(|v| (v.wave, v.iteration.y, v.iteration.x, v.tile, v.lane));
        let mut groups = Vec::new();
        for round in visits.chunk_by(|a, b| a.wave == b.wave && a.iteration == b.iteration) {
            self.rounds += 1;
            groups.clear();
            let mut largest = 0;
            for matches in round.chunk_by(|a, b| a.tile == b.tile) {
                self.partitions += 1;
                let saved = matches.len() as u64 - 1;
                if matches.len() == round.len() {
                    self.unanimous_savings += saved;
                }
                groups.push((matches[0].lane, saved));
                largest = largest.max(saved);
            }
            // Retiring a tile leaves the first lane of every other tile intact.
            // Elect in lane order, even when a singleton saves no increments.
            groups.sort_unstable_by_key(|&(lane, _)| lane);
            for (total, &(_, saved)) in self.marginal_savings.iter_mut().zip(&groups) {
                *total += saved;
            }
            self.max_savings += largest;
        }
    }
}

pub(super) fn report(page: &Page, input: &Inputs, tags: &[u32]) {
    let mut visits = Vec::new();
    for (pass, name) in ["count", "scatter"].into_iter().enumerate() {
        let mut stats = Stats::default();
        for region in &page.layout.regions {
            visits.clear();
            for tile in 0..region.extent.element_product() {
                let xy = region.origin + UVec2::new(tile % region.extent.x, tile / region.extent.x);
                let [start, n] = input.headers[(region.base + tile) as usize];
                for &rank in &input.ids[start as usize..(start + n) as usize] {
                    let local = rank - region.first;
                    assert!(local < region.count * page.layout.style.layers());
                    let tag = tags[2 * rank as usize + pass];
                    let lane = (tag >> 8) & 255;
                    assert!(lane < tag >> 16);
                    let leader = (local / THREADS) * THREADS + (tag & 255);
                    let [x, y, right, bottom, _, _]: [u32; 6] =
                        bytemuck::pod_read_unaligned(&input.records[rank as usize]);
                    let origin = UVec2::new(x, y) / (256 * SIDE);
                    assert!(
                        xy.cmpge(origin).all()
                            && (xy * (256 * SIDE)).cmplt(UVec2::new(right, bottom)).all()
                    );
                    visits.push(Visit {
                        wave: leader,
                        iteration: xy - origin,
                        tile,
                        lane,
                    });
                }
            }
            stats.actor(&mut visits);
        }
        let Stats {
            references,
            destinations,
            rounds,
            partitions,
            unanimous_savings,
            marginal_savings,
            max_savings,
        } = stats;
        let [first_savings, second, third, fourth] = marginal_savings;
        assert_eq!(references, input.ids.len() as u64);
        assert!(destinations <= partitions && partitions <= references);
        assert!(
            unanimous_savings <= first_savings
                && first_savings <= max_savings
                && max_savings <= references - partitions
        );
        assert!(marginal_savings.iter().sum::<u64>() <= references - partitions);
        eprintln!("wave_groups,{name},{first_savings},{second},{third},{fourth}");
        eprintln!(
            "wave_tiles,{name},{references},{destinations},{rounds},{partitions},{unanimous_savings},{first_savings},{max_savings}"
        );
    }
}

#[test]
fn tile_reuse_requires_same_actor_wave_and_loop_iteration() {
    let visit = |wave, dx, tile, lane| Visit {
        wave,
        iteration: UVec2::new(dx, 0),
        tile,
        lane,
    };
    let mut stats = Stats::default();
    stats.actor(&mut [
        visit(0, 0, 9, 2),
        visit(0, 0, 9, 1),
        visit(0, 0, 8, 0),
        visit(0, 1, 9, 0),
        visit(32, 0, 9, 0),
    ]);
    stats.actor(&mut [visit(0, 0, 9, 0), visit(0, 0, 9, 1)]);
    assert_eq!(
        stats,
        Stats {
            references: 7,
            destinations: 4,
            rounds: 4,
            partitions: 5,
            unanimous_savings: 1,
            marginal_savings: [1, 1, 0, 0],
            max_savings: 2
        }
    );
}

#[test]
fn bounded_grouping_elects_the_lowest_remaining_lane() {
    let replay = |tiles: &[u32]| {
        // Sparse writers arriving in reverse order, independent of scatter order.
        let mut visits: Vec<_> = tiles
            .iter()
            .zip(1_u32..)
            .map(|(&tile, i)| Visit {
                wave: 0,
                iteration: UVec2::ZERO,
                tile,
                lane: i * 2 - 1,
            })
            .collect();
        visits.reverse();
        let mut stats = Stats::default();
        stats.actor(&mut visits);
        stats.marginal_savings
    };
    assert_eq!(replay(&[]), [0; 4]);
    assert_eq!(replay(&[8, 7, 6, 5, 4]), [0; 4]);
    assert_eq!(replay(&[7; 8]), [7, 0, 0, 0]);
    // The fifth destination has the most matches but lies beyond the cap.
    assert_eq!(replay(&[9, 8, 5, 2, 8, 5, 5, 2, 0, 0, 0, 0]), [0, 1, 2, 1]);
    assert_eq!(
        replay(&[3, 3, 3, 2, 2, 3, 1, 1, 3, 2, 0, 3, 1, 3, 2, 3]),
        [7, 3, 2, 0]
    );
}
