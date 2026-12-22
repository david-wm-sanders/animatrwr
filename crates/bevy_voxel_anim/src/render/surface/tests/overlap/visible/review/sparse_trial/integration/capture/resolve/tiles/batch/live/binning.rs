//! Compare the 4G full scan with a sparse row-major triangle directory.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pathway {
    Scan,
    Bins,
    Reuse,
}

impl Pathway {
    pub(super) fn selected() -> Self {
        match std::env::var("RWR_MESH_PATH").as_deref() {
            Ok("scan") => Self::Scan,
            Ok("bins") | Err(_) => Self::Bins,
            Ok("reuse") => Self::Reuse,
            _ => panic!("expected scan, bins or reuse"),
        }
    }
}

fn tile(x: u32, y: u32) -> Tile {
    Tile {
        x,
        y,
        draws: Vec::new(),
        clouds: u32::MAX,
    }
}

// Retain the original scan as a measurement control. At 32 clouds every
// tile needs a batch header because bit 31 doubles as the mesh flag.
fn scan(size: UVec2, bounds: &[Rect], full: bool) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for y in (0..size.y).step_by(TILE as usize) {
        for x in (0..size.x).step_by(TILE as usize) {
            let origin = UVec2::new(x, y).as_vec2();
            let area = Rect::from_corners(origin, origin + UVec2::splat(TILE).as_vec2());
            let mut bin = tile(x, y);
            bin.draws = bounds
                .iter()
                .enumerate()
                .filter(|(_, b)| !area.intersect(**b).is_empty())
                .map(|(i, _)| u32::try_from(i).unwrap())
                .collect();
            tiles.push(bin);
        }
    }
    if !full && tiles.iter().any(|t| !t.draws.is_empty()) {
        tiles.retain(|t| !t.draws.is_empty());
    }
    tiles
}

pub(super) fn bins(size: UVec2, bounds: &[Rect], full: bool, path: Pathway) -> Vec<Tile> {
    if full || path == Pathway::Scan {
        return scan(size, bounds, full);
    }
    let viewport = Rect::from_corners(Vec2::ZERO, size.as_vec2());
    let mut active = std::collections::BTreeMap::new();
    for (i, bound) in bounds.iter().enumerate() {
        let clipped = viewport.intersect(*bound);
        if clipped.is_empty() {
            continue;
        }
        let first = clipped.min.floor().as_uvec2() / TILE;
        let end = clipped.max.ceil().as_uvec2().map(|v| v.div_ceil(TILE));
        for y in first.y..end.y {
            for x in first.x..end.x {
                // The map orders tiles, insertion order preserves stable IDs.
                active
                    .entry((y, x))
                    .or_insert_with(|| tile(x * TILE, y * TILE))
                    .draws
                    .push(u32::try_from(i).unwrap());
            }
        }
    }
    if active.is_empty() {
        // Initialise the capacity header for validation. This empty batch
        // owns no pixels, so finish_clouds handles the entire viewport.
        return vec![Tile {
            clouds: 0,
            ..tile(0, 0)
        }];
    }
    active.into_values().collect()
}

#[test]
fn sparse_bins_preserve_edges_draw_order_and_partial_tiles() {
    let size = UVec2::new(48, 40);
    let bounds = [
        Rect::new(-1., -1., 16., 16.),
        Rect::new(15.99, 16., 32.01, 41.),
        Rect::new(48., 0., 50., 10.),
        Rect::new(2., 2., 3., 3.),
        Rect::new(9., 1., 9., 12.),
        Rect::from_corners(Vec2::ZERO, size.as_vec2()),
    ];
    for n in 1..=bounds.len() {
        let identity = |t: Tile| (t.x, t.y, t.draws, t.clouds);
        assert!(
            bins(size, &bounds[..n], false, Pathway::Bins)
                .into_iter()
                .map(identity)
                .eq(scan(size, &bounds[..n], false).into_iter().map(identity))
        );
    }
    let empty = bins(size, &bounds[2..3], false, Pathway::Bins);
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].clouds, 0);
    assert_eq!(empty[0].draws.len(), 0);
    assert_eq!(bins(size, &bounds[..1], true, Pathway::Bins).len(), 9);
}
