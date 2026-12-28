//! Dispatch limits and storage shared by the mixed-scene queue trials.
//! Width counts tiles per batch, independently of the append slots per tile.
use super::shader::{kernel_bindings, validate};
use bevy::prelude::UVec2;
use bevy_msaa_oit::{MsaaOitError, experimental::CaptureGrid};

pub(in crate::render) const QUEUE: &str = include_str!("tile_queue.wesl");

pub(in crate::render) fn variant(width: u32) -> Option<&'static str> {
    match width {
        32 => None,
        64 => Some("WIDE_64"),
        128 => Some("WIDE_128"),
        256 => Some("WIDE_256"),
        _ => panic!("unsupported batch width {width}"),
    }
}

/// Byte sizes for batch headers, indirect commands and tile mappings.
pub(in crate::render) fn packing_layout(
    grid: UVec2,
    width: u32,
    groups: u32,
    limit: u64,
    rectangles: bool,
) -> Result<(u32, [u64; 3]), MsaaOitError> {
    let tiles = grid.x.checked_mul(grid.y).ok_or(MsaaOitError::Capacity)?;
    if !matches!(width, 32 | 64 | 128 | 256) {
        return Err(MsaaOitError::Capacity);
    }
    let batches = if rectangles {
        CaptureGrid::new(grid, width)
            .ok_or(MsaaOitError::Capacity)?
            .batches()
    } else {
        tiles.div_ceil(width)
    };
    let sizes = [
        u64::from(batches) * (4 + 8 * u64::from(width)),
        (u64::from(tiles) + u64::from(batches)) * 16,
        u64::from(tiles) * 16,
    ];
    if tiles == 0
        || tiles > u32::MAX / 3
        || groups < 4 * width
        || batches > groups
        || sizes.iter().any(|&n| n > limit)
    {
        return Err(MsaaOitError::Capacity);
    }
    Ok((batches, sizes))
}

fn layout(grid: UVec2, width: u32, groups: u32, limit: u64) -> Result<[u64; 3], MsaaOitError> {
    packing_layout(grid, width, groups, limit, false).map(|(_, sizes)| sizes)
}

#[test]
fn queue_layout_and_limits() {
    let module = validate(QUEUE, None).unwrap();
    assert_eq!(
        kernel_bindings(&module, "compact_rectangles"),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(kernel_bindings(&module, "compact_occupancy"), [5, 6, 7, 8]);
    assert_eq!(kernel_bindings(&module, "retry"), [0, 1, 5]);
    assert_eq!(
        kernel_bindings(&module, "compact_queue"),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(
        layout(UVec2::new(33, 1), 32, 128, 560).unwrap(),
        [520, 560, 528]
    );
    for (grid, groups, limit) in [
        (UVec2::ZERO, 128, 560),
        (UVec2::new(33, 1), 128, 559),
        (UVec2::new(1, 1), 127, 560),
        (UVec2::new(4097, 1), 128, u64::MAX),
        (UVec2::new(u32::MAX / 3 + 1, 1), u32::MAX, u64::MAX),
        (UVec2::splat(65536), u32::MAX, u64::MAX),
    ] {
        assert_eq!(layout(grid, 32, groups, limit), Err(MsaaOitError::Capacity));
    }
}

#[test]
fn queue_width_matches_shader_and_header_stride() {
    for width in [32, 64, 128, 256] {
        let module = validate(QUEUE, variant(width)).unwrap();
        for (name, size) in [
            ("retry", 1),
            ("compact_queue", width),
            ("compact_rectangles", width),
            ("compact_occupancy", width),
        ] {
            let entry = module.entry_points.iter().find(|e| e.name == name).unwrap();
            assert_eq!(entry.workgroup_size, [size, 1, 1], "{name}");
        }
        let grid = UVec2::new(width + 1, 1);
        let w = u64::from(width);
        assert_eq!(
            layout(grid, width, 4 * width, u64::MAX).unwrap(),
            [8 + 16 * w, 16 * (w + 3), 16 * (w + 1)]
        );
        assert!(layout(grid, width, 4 * width - 1, u64::MAX).is_err());
    }
    for width in [0, 33, 512, u32::MAX] {
        assert!(layout(UVec2::ONE, width, 1024, 4096).is_err());
    }
}

#[test]
fn rectangular_batches_charge_each_partial_row() {
    // A flat list can wrap the 33rd tile onto the next row. A scissor cannot.
    let grid = UVec2::new(33, 65);
    assert_eq!(
        packing_layout(grid, 32, 128, u64::MAX, false).unwrap().0,
        68
    );
    let sizes = [130 * 260, (33 * 65 + 130) * 16, 33 * 65 * 16];
    let limit = sizes[1];
    assert_eq!(packing_layout(grid, 32, 130, limit, true), Ok((130, sizes)));
    for (groups, bytes) in [(129, limit), (130, limit - 1)] {
        assert_eq!(
            packing_layout(grid, 32, groups, bytes, true),
            Err(MsaaOitError::Capacity)
        );
    }
}
