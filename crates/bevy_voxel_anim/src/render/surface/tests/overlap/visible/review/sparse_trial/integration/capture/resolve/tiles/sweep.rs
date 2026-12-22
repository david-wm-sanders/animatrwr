//! Vary the occupied area without moving either cloud. A second pane
//! arrangement adds sort work without changing the union of occupied tiles.
use super::*;

// Coordinates in the original 256² projection. Multiples of four align to
// whole 8 × 8 tiles at both test scales. Leave a gap for the raised arm.
const WIDTHS: [u16; 5] = [4, 12, 24, 36, 48];
// At 1024², two logical pixels form a whole tile. Resolve the interval
// between the last two widths in a separate supervised process.
const FINE: [u16; 5] = [38, 40, 42, 44, 46];

pub(super) fn rectangles(width: u16) -> [Rect; 6] {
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
fn sweep_fits_one_mesh_node_per_sample() {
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

#[test]
#[ignore = "supervised HDR coverage sweep, release only for timings"]
fn tile_sweep() {
    let label = supervised_case();
    let (candidate, case) = Dispatch::comparison(&label);
    let (name, _) = case.split_once(',').expect("sweep requires a width");
    let grid = Grid::parse(case, name).expect("invalid sweep width");
    let widths: &[u16] = match (name, grid.width) {
        ("sweep" | "sweep-cost", 512 | 1024) => &WIDTHS,
        ("fine" | "fine-cost", 1024) => &FINE,
        ("profile" | "profile-cost", 1024) => &[4, 44],
        _ => panic!("use sweep[-cost],512|1024 or fine[-cost],1024 or profile[-cost],1024"),
    };
    let timed = name.ends_with("-cost");
    if timed {
        assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
    }
    let (mut app, camera) = fixture_app(&label, grid);
    let control = (!timed).then(|| correctness::compare_half_opacity(&mut app, camera));
    let trial = Tiled::new(&app, grid, candidate);
    let patch_tiles = (112 * grid.scale / SIDE).pow(2) as usize;
    let mut previous_empty = grid.count;
    for &width in widths {
        let panes =
            rectangles(width).map(|rect| Pane::new(rect, [0.02; 2], Vec4::new(0., 1., 0., 0.5)));
        let mut apart = [0; 4];
        for (kind, count) in [("apart", 5), ("stack", 6)] {
            let case = Case {
                name: &format!("{kind}-{width}"),
                panes: &panes[..count],
                background: Vec4::ZERO,
                opaque: 0.,
            };
            if let Some(frame) = &control {
                let counts = trial.verify(Some(frame), &case);
                if count == 5 {
                    assert_eq!(counts[3], 0, "border overlaps a cloud");
                    assert!(counts[0] < previous_empty);
                    previous_empty = counts[0];
                    apart = counts;
                } else {
                    // Adding the patch may only turn cloud-only tiles into
                    // mixed tiles. The empty and mesh-only sets stay fixed.
                    let [empty, cloud, mesh, _] = apart;
                    assert_eq!(counts, [empty, cloud - patch_tiles, mesh, patch_tiles]);
                }
            } else {
                cost::measure_shared(&trial, &case, true, name == "profile-cost");
            }
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
