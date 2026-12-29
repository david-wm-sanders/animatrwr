//! CPU tile layout, draw stack limits and timestamp accounting.
use super::super::overlap::SIZE;
use super::{SIDE, capture::Node};
use bevy::prelude::*;

// The original square cases run in separate supervised processes.
// Limit the largest mesh binding to 1024² pixels × 4 lanes × 32 bytes.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub width: u32,
    pub height: u32,
    pub groups: u32,
    pub count: usize,
    pub samples: usize,
    pub nodes: usize,
    pub bytes: u64,
    pub scale: u32,
}

impl Grid {
    pub fn parse(label: &str, expected: &str) -> Option<Self> {
        let (name, width) = label.split_once(',').unwrap_or((label, "256"));
        if name != expected {
            return None;
        }
        let width = match width {
            "256" => SIZE,
            "512" => 512,
            "1024" => 1024,
            _ => return None,
        };
        Some(Self::new(width, width))
    }

    pub fn workgroups(self) -> [u32; 2] {
        [self.groups, self.height.div_ceil(SIDE)]
    }

    pub fn new(width: u32, height: u32) -> Self {
        let groups = width.div_ceil(SIDE);
        let samples = width * height * 4;
        Self {
            width,
            height,
            groups,
            count: (groups * height.div_ceil(SIDE)) as usize,
            samples: samples as usize,
            nodes: samples as usize,
            bytes: u64::from(samples) * 8,
            scale: width / SIZE,
        }
    }
}

#[test]
fn bounded_square_trials() {
    for (label, width) in [
        ("tiles", 256),
        ("tiles,256", 256),
        ("tiles,512", 512),
        ("tiles,1024", 1024),
    ] {
        let grid = Grid::parse(label, "tiles").unwrap();
        assert_eq!(grid.width, width);
        assert_eq!(grid.groups * SIDE, width);
        assert_eq!(grid.count * 64 * 4, grid.samples);
        assert_eq!(grid.bytes, u64::from(width).pow(2) * 32);
        assert!(grid.samples * size_of::<Node>() <= 128 * 1024 * 1024);
    }
    for label in ["tiles,0", "tile-cost,512", "tiles,1024,1", "tiles,2048"] {
        assert!(Grid::parse(label, "tiles").is_none());
    }
}

pub struct Stack {
    pub grid: Grid,
    pub border: u16,
    pub depths: &'static [usize],
    pub per_layer: usize,
}

impl Stack {
    pub fn parse(label: &str) -> Self {
        let (name, _) = label.split_once(',').unwrap();
        let mut grid = Grid::parse(label, name).unwrap();
        let name = name
            .strip_suffix("-desc-cost")
            .or_else(|| name.strip_suffix("-cost"))
            .unwrap_or(name);
        let (border, depths): (u16, &[usize]) = match (name, grid.width) {
            ("sparse", 256 | 512) => (4, &[1, 2, 4, 8]),
            ("sparse", 1024) => (4, &[1, 2, 4]),
            ("wide", 512) => (44, &[1, 2, 4]),
            _ => panic!("use sparse[-cost],256|512|1024 or wide[-cost],512"),
        };
        // Area of sides, bottom, split top and central patch in logical pixels.
        // All edges are integral and all four lanes pass opaque depth.
        let w = usize::from(border);
        let area = 512 * w + (256 - 2 * w) * w + (192 - 2 * w) * w + 112 * 112;
        let per_layer = area * (grid.scale as usize).pow(2) * 4;
        grid.nodes = per_layer * depths.last().unwrap();
        Self {
            grid,
            border,
            depths,
            per_layer,
        }
    }
}

#[test]
fn stack_capacity_stays_within_the_verified_binding_limit() {
    for label in ["sparse,256", "sparse,512", "wide,512", "sparse,1024"] {
        let stack = Stack::parse(label);
        let grid = stack.grid;
        assert!(grid.nodes * size_of::<Node>() <= 128 * 1024 * 1024);
        assert_eq!(grid.nodes, stack.per_layer * stack.depths.last().unwrap());
        assert_eq!(
            stack.per_layer,
            if stack.border == 4 { 16320 } else { 47040 } * (grid.scale as usize).pow(2) * 4
        );
    }
}

// Coordinates in the original 256² projection. Multiples of four align to
// whole 8 × 8 tiles at both test scales. Leave a gap for the raised arm.
pub const WIDTHS: [u16; 5] = [4, 12, 24, 36, 48];
// At 1024², two logical pixels form a whole tile. Resolve the interval
// between the last two widths in a separate supervised process.
pub const FINE: [u16; 5] = [38, 40, 42, 44, 46];

pub fn rectangles(width: u16) -> [Rect; 6] {
    let w = f32::from(width);
    let far = 256. - w;
    [
        Rect::new(0., 0., w, 256.),
        Rect::new(far, 0., 256., 256.),
        Rect::new(w, far, far, 256.),
        Rect::new(w, 0., 96., w),
        Rect::new(160., 0., far, w),
        Rect::new(72., 72., 184., 184.),
    ]
}

#[test]
pub fn sweep_fits_one_mesh_node_per_sample() {
    for width in WIDTHS.into_iter().chain(FINE) {
        let bounds = rectangles(width);
        for (i, rect) in bounds.iter().enumerate() {
            assert!(!rect.is_empty());
            for other in &bounds[..i] {
                assert!(rect.intersect(*other).is_empty());
            }
        }
    }
}

pub fn stage_ticks(times: &[u64]) -> [u64; 4] {
    match *times {
        [start, capture, resolve, blend] => {
            [capture - start, 0, resolve - capture, blend - resolve]
        }
        [start, capture, masks, resolve, blend] => [
            capture - start,
            masks - capture,
            resolve - masks,
            blend - resolve,
        ],
        _ => unreachable!(),
    }
}

#[test]
fn profile_preserves_the_whole_interval() {
    assert_eq!(stage_ticks(&[10, 12, 19, 22]), [2, 0, 7, 3]);
    assert_eq!(stage_ticks(&[10, 12, 13, 19, 22]), [2, 1, 6, 3]);
}
