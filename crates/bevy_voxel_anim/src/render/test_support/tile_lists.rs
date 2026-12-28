//! Tile spans shared by the mixed mesh/cloud scan, bounded append and indirect queue trials.
//! Rectangles use tile coordinates. Readback keys are pixel origins in (row, column) order.
use super::shader::{kernel_bindings, validate};
use bevy::prelude::{URect, UVec2};
use bevy_msaa_oit::{MsaaOitError, experimental::TileLists};

pub(in crate::render) const SPANS: &str = include_str!("tile_lists.wesl");
pub(in crate::render) const CLOUD: u32 = u32::MAX;

#[test]
fn span_bindings_match_compact_scan() {
    let module = validate(SPANS, None).unwrap();
    for entry in &module.entry_points {
        assert_eq!(entry.workgroup_size, [128, 1, 1]);
    }
    assert_eq!(kernel_bindings(&module, "count_spans"), [0, 4, 5, 8]);
    assert_eq!(kernel_bindings(&module, "scatter_spans"), [0, 4, 5, 8, 11]);
}

pub(in crate::render) fn span_input(grid: UVec2, spans: &[URect], slots: u32) -> Vec<[u32; 4]> {
    let mut input = vec![[grid.x, slots, 0, 0]];
    for r in spans {
        assert!(r.min.cmple(r.max).all() && r.max.cmple(grid).all());
        input.push([r.min.x, r.min.y, r.max.x, r.max.y]);
    }
    input
}

pub(in crate::render) fn references(spans: &[URect]) -> Result<u32, MsaaOitError> {
    spans.iter().try_fold(0u32, |total, span| {
        span.width()
            .checked_mul(span.height())
            .and_then(|n| total.checked_add(n))
            .ok_or(MsaaOitError::Capacity)
    })
}

pub(in crate::render) fn append_sizes(
    grid: UVec2,
    jobs: u32,
    slots: u32,
    limit: u64,
) -> Result<[u64; 4], MsaaOitError> {
    let tiles = grid.x.checked_mul(grid.y).ok_or(MsaaOitError::Capacity)?;
    let entries = tiles.checked_mul(slots).ok_or(MsaaOitError::Capacity)?;
    let bytes = [
        (u64::from(jobs) + 1) * 16,
        u64::from(tiles) * 4,
        4,
        u64::from(entries) * 4,
    ];
    if jobs == 0 || bytes.iter().any(|&n| n == 0 || n > limit) {
        return Err(MsaaOitError::Capacity);
    }
    Ok(bytes)
}

#[test]
fn append_layout_and_limits() {
    let module = validate(SPANS, Some("APPEND")).unwrap();
    assert_eq!(kernel_bindings(&module, "append_spans"), [0, 4, 7, 8]);
    assert_eq!(module.entry_points[0].workgroup_size, [128, 1, 1]);
    let grid = UVec2::new(240, 135);
    assert_eq!(
        append_sizes(grid, 3, 64, 8_294_400).unwrap(),
        [64, 129_600, 4, 8_294_400]
    );
    for (size, slots, limit) in [
        (grid, 64, 8_294_399),
        (grid, 0, u64::MAX),
        (UVec2::splat(32768), 4, u64::MAX),
    ] {
        assert_eq!(
            append_sizes(size, 3, slots, limit),
            Err(MsaaOitError::Capacity)
        );
    }
}

pub(in crate::render) fn unpack_compact(
    columns: u32,
    headers: Vec<[u32; 2]>,
    ids: &[u32],
) -> TileLists {
    let mut cursor = 0;
    let ranges = headers.into_iter().map(|[start, len]| {
        assert_eq!(cursor, start);
        cursor += len;
        (start, len)
    });
    tile_lists(columns, ranges, ids)
}

fn tile_lists(columns: u32, ranges: impl Iterator<Item = (u32, u32)>, ids: &[u32]) -> TileLists {
    let mut result = TileLists::new();
    for (tile, (start, len)) in ranges.enumerate() {
        if len == 0 {
            continue;
        }
        let mut draws = ids[start as usize..(start + len) as usize].to_vec();
        // Atomic scatter can permute IDs. Restore stable instance runs for
        // the existing CPU encoder. Never use the scatter slot as a tie key.
        draws.sort_unstable();
        if draws.last() == Some(&CLOUD) {
            draws.pop();
        }
        let tile = u32::try_from(tile).unwrap();
        result.insert((tile / columns * 16, tile % columns * 16), draws);
    }
    result
}

pub(in crate::render) fn unpack_append(
    columns: u32,
    slots: u32,
    counts: Vec<u32>,
    ids: &[u32],
) -> TileLists {
    let ranges = counts.into_iter().enumerate().map(|(tile, n)| {
        assert!(n <= slots);
        (u32::try_from(tile).unwrap() * slots, n)
    });
    tile_lists(columns, ranges, ids)
}

#[test]
fn both_layouts_preserve_ranks_and_cloud_only_tiles() {
    // Mesh rank zero was clipped. The other two arrived out of order.
    // The cloud touches both occupied tiles, including one without a mesh.
    let expected = TileLists::from([((0, 16), vec![1, 2]), ((16, 16), vec![])]);
    let headers = vec![[0, 0], [0, 3], [3, 0], [3, 1]];
    assert_eq!(unpack_compact(2, headers, &[CLOUD, 2, 1, CLOUD]), expected);

    // Stale values in unused slots must not escape into the draw lists.
    let mut slots = [99; 16];
    slots[4..7].copy_from_slice(&[2, CLOUD, 1]);
    slots[12] = CLOUD;
    assert_eq!(unpack_append(2, 4, vec![0, 3, 0, 1], &slots), expected);
}

#[test]
fn retry_capacity_includes_the_cloud_and_rejects_overflow() {
    let tile = URect::new(1, 0, 2, 1);
    let spans = [URect::default(), tile, tile, URect::new(1, 0, 2, 2)];
    assert_eq!(
        span_input(UVec2::splat(2), &spans, 32),
        [
            [2, 32, 0, 0],
            [0; 4],
            [1, 0, 2, 1],
            [1, 0, 2, 1],
            [1, 0, 2, 2],
        ]
    );
    assert_eq!(references(&spans), Ok(4));
    let full = URect::new(0, 0, u32::MAX, 1);
    assert_eq!(references(&[full, tile]), Err(MsaaOitError::Capacity));
    assert_eq!(
        references(&[URect::new(0, 0, 65536, 65536)]),
        Err(MsaaOitError::Capacity)
    );
}
