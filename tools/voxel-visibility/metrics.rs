//! Compare individual sample IDs before combining both layers for voxel counts.
use bevy_voxel_anim::diagnostics::Frame;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Default)]
struct Differences {
    occupied: u32,
    changed_depth: u32,
    max_ulp: u32,
    over_one: u32,
    empty_ref: u32,
    empty_compute: u32,
    wrong_slot: u32,
    wrong_layer: u32,
    layer_and_point: u32,
    same_layer: u32,
    ordering: u32,
    max_order_ulp: u32,
    edges: u32,
}

impl Differences {
    fn observe(&mut self, id: u32, other: u32, ulps: u32, both_covered: bool) {
        if id == 0 && other == 0 {
            return;
        }
        self.occupied += 1;
        if id == other {
            assert!(both_covered);
            self.changed_depth += u32::from(ulps != 0);
            self.max_ulp = self.max_ulp.max(ulps);
            self.over_one += u32::from(ulps > 1);
            return;
        }
        if both_covered {
            self.ordering += 1;
            self.max_order_ulp = self.max_order_ulp.max(ulps);
        } else {
            self.edges += 1;
        }
        if id == 0 {
            self.empty_ref += 1;
        } else if other == 0 {
            self.empty_compute += 1;
        } else if (id - 1) >> 15 != (other - 1) >> 15 {
            self.wrong_slot += 1;
        } else if (id - 1) >> 1 == (other - 1) >> 1 {
            self.wrong_layer += 1;
        } else if (id ^ other) & 1 != 0 {
            self.layer_and_point += 1;
        } else {
            self.same_layer += 1;
        }
    }
}

fn mark(bits: &mut [u32], owner: u32) {
    if let Some(n) = owner.checked_sub(1) {
        let n = n as usize;
        bits[n / 64 * 2 + (n & 1)] |= 1 << ((n >> 1) & 31);
    }
}

fn counts(reference: &[u32], candidate: &[u32]) -> [u32; 3] {
    let mut totals = [0; 3];
    for (a, b) in reference.chunks_exact(2).zip(candidate.chunks_exact(2)) {
        let visible = a[0] | a[1];
        let predicted = b[0] | b[1];
        totals[0] += visible.count_ones();
        totals[1] += (visible & !predicted).count_ones();
        totals[2] += (predicted & !visible).count_ones();
    }
    totals
}

fn words(path: &Path, data: &[u32]) -> io::Result<()> {
    let bytes: Vec<_> = data.iter().flat_map(|w| w.to_le_bytes()).collect();
    fs::write(path, bytes)
}

// One bit per margin/tolerance pair, in project.wgsl order. Each wider
// tolerance or larger margin must keep every previous candidate.
const MARGINS: [u32; 4] = [0, 1, 2, 4];
const ULPS: [u32; 6] = [0, 1, 2, 4, 8, 16];
const SETTINGS: usize = MARGINS.len() * ULPS.len();
const ALL: u32 = (1 << SETTINGS) - 1;

fn check_mask(mask: u32, strict: bool) {
    assert_eq!(mask & !ALL, 0);
    assert!(!strict || mask == ALL, "lost a strict compute winner");
    let group = (1 << ULPS.len()) - 1;
    for i in 0..MARGINS.len() {
        let row = (mask >> (i * ULPS.len())) & group;
        assert_eq!((row << 1) & group & !row, 0, "depth regression");
    }
    assert_eq!((mask << ULPS.len()) & ALL & !mask, 0, "margin regression");
}

fn save_masks(path: &Path, frame: &Frame, strict: &[u32], unique: u32) -> io::Result<()> {
    let mut missing = [0u32; SETTINGS];
    let mut extra = [0u32; SETTINGS];
    let mut submitted = 0;
    // Save the exact masks in stable character order for the repeat check.
    let mut draws: Vec<_> = frame.draws.iter().collect();
    draws.sort_unstable_by_key(|d| d.entity);
    let mut raw = io::BufWriter::new(fs::File::create(path.with_extension("candidates"))?);
    for d in draws {
        assert_eq!(d.candidates.len(), d.points as usize);
        submitted += d.points;
        for (point, &mask) in d.candidates.iter().enumerate() {
            raw.write_all(&mask.to_le_bytes())?;
            let i = d.slot as usize * 1024 + point / 32 * 2;
            let won = |bits: &[u32]| (bits[i] | bits[i + 1]) & (1 << (point % 32)) != 0;
            check_mask(mask, won(strict));
            // Iterate only the settings disagreeing with the hardware union.
            let (mut differences, counts) = if won(&frame.winners) {
                (ALL ^ mask, &mut missing)
            } else {
                (mask, &mut extra)
            };
            while differences != 0 {
                counts[differences.trailing_zeros() as usize] += 1;
                differences &= differences - 1;
            }
        }
    }
    raw.flush()?;
    let mut csv = io::BufWriter::new(fs::File::create(path)?);
    writeln!(
        csv,
        "margin,ulps,submitted,reference,retained,missing,extra"
    )?;
    for (m, margin) in MARGINS.iter().enumerate() {
        for (u, ulps) in ULPS.iter().enumerate() {
            let i = m * ULPS.len() + u;
            let retained = unique - missing[i] + extra[i];
            writeln!(
                csv,
                "{margin},{ulps},{submitted},{unique},{retained},{},{}",
                missing[i], extra[i]
            )?;
        }
    }
    csv.flush()
}

fn save_redraw(path: &Path, label: &str, frame: &Frame) -> io::Result<()> {
    let Some(stats) = &frame.redraw else {
        return Ok(());
    };
    let [owners, depths, colors] = stats.differences;
    // One pair of reference words per 32 points, main then outline.
    let outline_only: u32 = frame
        .winners
        .chunks_exact(2)
        .map(|pair| (pair[1] & !pair[0]).count_ones())
        .sum();
    let mut log = fs::File::create(path)?;
    writeln!(
        log,
        "runs,occupied,owner_diff,depth_diff,color_diff,pixels,pixel_diff,outline_only"
    )?;
    writeln!(
        log,
        "{},{},{owners},{depths},{colors},{},{},{outline_only}",
        stats.runs, stats.occupied, stats.occupied_pixels, stats.pixel_differences
    )?;
    if label == "empty" {
        assert_eq!(
            (stats.runs, stats.occupied, stats.occupied_pixels),
            (0, 0, 0),
            "stale empty view"
        );
    } else {
        assert!(
            stats.runs > 0 && stats.occupied > 0 && stats.occupied_pixels > 0,
            "empty redraw control at {label}"
        );
    }
    assert_eq!(stats.differences, [0; 3], "redraw mismatch at {label}");
    assert_eq!(stats.pixel_differences, 0, "resolve mismatch at {label}");
    Ok(())
}

pub(super) fn save(dir: &Path, label: &str, frame: &Frame, keep_samples: bool) -> io::Result<()> {
    let path = |ext: &str| dir.join(format!("{label}.{ext}"));
    save_redraw(&path("redraw"), label, frame)?;
    // Keep the extra controls separate from the original 216-frame CSV.
    if label == "empty" {
        return Ok(());
    }
    if label == "restored" {
        return words(&path("ids"), &frame.reference);
    }
    let mut diff = Differences::default();
    let mut reference = vec![0u32; frame.winners.len()];
    let mut candidate = vec![0u32; frame.winners.len()];
    let mut owners = Vec::new();
    if keep_samples {
        owners.reserve(frame.reference.len());
    }
    for (i, &id) in frame.reference.iter().enumerate() {
        let (other, ulps, both) = frame.prediction(i);
        mark(&mut reference, id);
        mark(&mut candidate, other);
        diff.observe(id, other, ulps, both);
        if keep_samples {
            owners.push(other);
        }
    }
    assert_eq!(reference, frame.winners);
    assert!(
        reference
            .iter()
            .zip(&frame.coverage)
            .all(|(w, c)| w & !c == 0)
    );
    assert!(diff.occupied > 0);
    let [unique, missing, extra] = counts(&reference, &candidate);
    save_masks(&path("masks"), frame, &candidate, unique)?;
    let fields = [
        frame.hits[0],
        frame.hits[1],
        frame.extra[0],
        frame.extra[1],
        frame.missed[0],
        frame.missed[1],
        diff.occupied,
        diff.changed_depth,
        diff.max_ulp,
        diff.over_one,
        diff.empty_ref,
        diff.empty_compute,
        diff.wrong_slot,
        diff.wrong_layer,
        diff.layer_and_point,
        diff.same_layer,
        diff.ordering + diff.edges,
        diff.ordering,
        diff.max_order_ulp,
        diff.edges,
        diff.empty_ref + diff.empty_compute,
        unique,
        missing,
        extra,
    ];
    let mut csv = fs::File::create(path("csv"))?;
    writeln!(
        csv,
        "main_hits,outline_hits,extra_main,extra_outline,missed_main,missed_outline,union,z_changes,max_ulp,z_gt1,empty_ref,empty_compute,wrong_slot,wrong_layer,layer_and_point,same_layer,diff,ordering,max_order_ulp,edges,silhouette,unique,missing,extra"
    )?;
    writeln!(csv, "{}", fields.map(|v| v.to_string()).join(","))?;
    let mut draws = fs::File::create(path("draws"))?;
    writeln!(draws, "slot,entity,points,remap_start,survivors")?;
    for d in &frame.draws {
        writeln!(
            draws,
            "{},{:?},{},{},{}",
            d.slot, d.entity, d.points, d.remap_start, d.survivors
        )?;
    }
    words(&path("bits"), &reference)?;
    if keep_samples {
        words(&path("coverage"), &frame.coverage)?;
        words(&path("ids"), &frame.reference)?;
        words(&path("compute"), &owners)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conservative_masks_can_start_at_each_threshold() {
        check_mask(ALL, true);
        check_mask(0, false);
        for m in 0..MARGINS.len() {
            for u in 0..ULPS.len() {
                let row = (1 << ULPS.len()) - (1 << u);
                let mask = (m..MARGINS.len()).fold(0, |bits, i| bits | (row << (i * ULPS.len())));
                check_mask(mask, false);
            }
        }
    }

    #[test]
    #[should_panic(expected = "depth regression")]
    fn rejects_losing_a_point_with_more_depth_tolerance() {
        check_mask(ALL ^ 2, false);
    }

    #[test]
    #[should_panic(expected = "margin regression")]
    fn rejects_losing_a_point_with_more_margin() {
        check_mask(ALL ^ (1 << ULPS.len()), false);
    }

    #[test]
    fn combines_layers_but_distinguishes_character_slots() {
        let mut a = vec![0; 2048];
        let mut b = a.clone();
        for id in [0, 1, 2, 65, 32769] {
            mark(&mut a, id);
        }
        for id in [2, 65, 32771] {
            mark(&mut b, id);
        }
        assert_eq!(counts(&a, &b), [3, 1, 1]);
    }
    #[test]
    fn separates_background_layer_and_depth_changes() {
        let mut stats = Differences::default();
        for (a, b, common) in [
            (0, 0, false),
            (1, 1, true),
            (1, 2, true),
            (3, 0, false),
            (0, 2, false),
            (3, 32771, false),
        ] {
            stats.observe(a, b, 3, common);
        }
        assert_eq!((stats.occupied, stats.edges, stats.ordering), (5, 3, 1));
        assert_eq!(
            (stats.wrong_slot, stats.wrong_layer, stats.changed_depth),
            (1, 1, 1)
        );
        assert_eq!((stats.empty_ref, stats.empty_compute), (1, 1));
    }
}
