//! Reference composition only. Keep independent expansion on the host so
//! neither the approximate owner budget nor a live view can hide an error.
use super::*;
pub(in super::super) mod effects;
pub(in super::super) mod gpu;

// Device depth bits, straight linear RGB8, opacity bits, diagnostic kind.
type Hit = [u32; 4];
const BODY: u32 = 1;
const INNER: u32 = 2;
const OUTER: u32 = 3;
const HALO: u32 = 4;

#[derive(Clone, Copy)]
struct Style {
    inner: i32,
    outer: i32,
    opacity: f32,
    glow: bool,
    edge: u32,
}

fn width(projected: f32, limits: std::ops::RangeInclusive<i32>) -> i32 {
    let px = if projected >= 440. {
        2
    } else if projected >= 240. {
        3
    } else {
        4
    };
    px.clamp(*limits.start(), *limits.end())
}

fn fade(distance: f32) -> f32 {
    let t = ((distance - 2.) / 6.).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Scatter boundary samples into the same sample lane. Never recursively
// dilate the result. Ties use the front seed then the first raster address.
fn seeds(layer: &Layer, size: UVec2, near: f32, style: Style) -> Vec<(u32, usize)> {
    seed_search(layer, size, near, style, false)
}

fn seed_search(
    layer: &Layer,
    size: UVec2,
    near: f32,
    style: Style,
    precise: bool,
) -> Vec<(u32, usize)> {
    let stride = size.x as usize * 4;
    let mut best = vec![(u32::MAX, 0usize); layer.len()];
    for (i, &[z, _, _]) in layer.iter().enumerate() {
        if z == 0 {
            continue;
        }
        let x = (i % stride) / 4;
        let y = i / stride;
        let border = (i >= stride && layer[i - stride][0] == 0)
            || (i + stride < layer.len() && layer[i + stride][0] == 0)
            || (x > 0 && layer[i - 4][0] == 0)
            || (x + 1 < size.x as usize && layer[i + 4][0] == 0);
        let radius = if !border {
            style.inner
        } else if style.glow {
            16
        } else {
            style.outer
        };
        let distance = near / f32::from_bits(z);
        for dy in -radius..=radius {
            let Some(row) = y
                .checked_add_signed(dy as isize)
                .filter(|r| *r < size.y as usize)
            else {
                continue;
            };
            for dx in -radius..=radius {
                let Some(col) = x
                    .checked_add_signed(dx as isize)
                    .filter(|c| *c < size.x as usize)
                else {
                    continue;
                };
                let j = row * stride + col * 4 + i % 4;
                let dst = layer[j][0];
                let d2 = (dx * dx + dy * dy).unsigned_abs();
                if dst == 0 {
                    if !border || d2 > (radius * radius).unsigned_abs() {
                        continue;
                    }
                } else if z <= dst
                    || dx.abs().max(dy.abs()) > style.inner
                    || if precise {
                        f64::from(near) / f64::from(f32::from_bits(dst))
                            - f64::from(near) / f64::from(f32::from_bits(z))
                            < 2.5
                    } else {
                        near / f32::from_bits(dst) - distance < 2.5
                    }
                {
                    continue;
                }
                let (old, k) = best[j];
                if d2 < old || (d2 == old && z > layer[k][0]) {
                    best[j] = (d2, i);
                }
            }
        }
    }
    best
}

fn expand(layer: &Layer, size: UVec2, near: f32, style: Style) -> Vec<Hit> {
    seeds(layer, size, near, style)
        .into_iter()
        .enumerate()
        .map(|(i, (d2, j))| {
            let (src, rgb, weight, kind) = if d2 == u32::MAX {
                if layer[i][0] == 0 {
                    return [0; 4];
                }
                (i, layer[i][1], 1., BODY)
            } else if layer[i][0] != 0 {
                (j, 0, 1., INNER)
            } else if d2 <= (style.outer * style.outer).unsigned_abs() {
                (j, style.edge, 1., OUTER)
            } else {
                (j, 0xff_ff_c8_20, 0.65 * f32::from_bits(layer[i][2]), HALO)
            };
            let depth = layer[src][0];
            let alpha = style.opacity * weight * fade(near / f32::from_bits(depth));
            if alpha == 0. {
                return [0; 4];
            }
            [depth, rgb, alpha.to_bits(), kind]
        })
        .collect()
}

fn image(scene: &Scene, near: f32, style: Style) -> Vec<Hit> {
    let mut rows = vec![[
        scene.size.x,
        u32::try_from(scene.layers.len()).unwrap(),
        u32::try_from(scene.wall.len()).unwrap(),
        0,
    ]];
    rows.extend(scene.wall.iter().map(|&w| [w, 0, 0, 0]));
    for (i, layer) in scene.layers.iter().enumerate() {
        let mut s = style;
        if i > 0 && s.edge != 0 {
            s.edge = 0xff48_40ff;
        }
        let hits = expand(layer, scene.size, near, s);
        let mut counts = [0usize; 5];
        for h in &hits {
            counts[h[3] as usize] += 1;
        }
        eprintln!("owner,{i},{counts:?}");
        rows.extend(hits);
    }
    rows
}

pub(super) fn save(tag: &str, bytes: &[u8]) {
    let base = std::path::PathBuf::from(std::env::var_os("RWR_CONTOURS").unwrap());
    std::fs::File::create_new(base.with_extension(format!("{tag}.bin")))
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

pub(super) fn run(
    world: &World,
    scene: &Scene,
    screen: UVec2,
    mixed: bool,
    tile_masks: Option<&[u32]>,
) {
    if mixed {
        board(world, true);
        return;
    }
    let view = world
        .get::<ExtractedView>(world.resource::<Route>().view)
        .unwrap();
    let clip = view.clip_from_view;
    let near = clip.w_axis.z;
    let focal = clip.y_axis.y * f32::from(u16::try_from(screen.y).unwrap()) * 0.5;
    let name = std::env::var("RWR_OUTLINE_CASE").unwrap();
    let target = match name.as_str() {
        "touch" | "tie" | "wall" => 1.,
        "side" | "crossed" | "oblique" => 26.,
        _ => 27.5,
    };
    let distance = view
        .world_from_view
        .translation()
        .distance(Vec3::Y * target);
    let projected = focal * 55. / distance;
    let outer = width(projected, 2..=4);
    let layer = &scene.layers[0];
    let first = layer.iter().position(|h| h[0] != 0).unwrap();
    let last = layer.iter().rposition(|h| h[0] != 0).unwrap();
    let stride = scene.size.x as usize * 4;
    let height = u16::try_from(last / stride - first / stride + 1).unwrap();
    eprintln!(
        "combined,{},{},{near},{projected},{outer},{height},{}",
        scene.size.x,
        scene.size.y,
        width(f32::from(height), 2..=4)
    );
    for (i, data) in scene.layers.iter().enumerate() {
        save(&format!("layer{i}"), bytemuck::cast_slice(data));
    }
    save("wall", bytemuck::cast_slice(&scene.wall));
    let style = Style {
        inner: if outer == 2 { 2 } else { 1 },
        outer,
        opacity: 1.,
        glow: false,
        edge: 0,
    };
    // The exact path keeps every cloud. Compare the independent expansion
    // against the untruncated tile masks before trusting the GPU resolve.
    let check_tiles = |rows: &[Hit]| {
        if let Some(masks) = tile_masks {
            let stride = scene.size.x as usize;
            for (owner, hits) in rows[1..].chunks_exact(scene.wall.len()).skip(1).enumerate() {
                for (i, hit) in hits.iter().enumerate() {
                    if hit[3] != 0 {
                        let tile = i / 4 / stride / 8 * stride.div_ceil(8) + i / 4 % stride / 8;
                        assert_ne!(
                            masks[tile] & (1 << owner),
                            0,
                            "lost owner {owner} at sample {i}"
                        );
                    }
                }
            }
        }
    };
    let plain = image(scene, near, style);
    check_tiles(&plain);
    gpu::check(world, scene.size, "plain", &plain, None);
    if matches!(name.as_str(), "pair" | "near" | "cowboy" | "wall" | "trio") {
        let ghost = image(
            scene,
            near,
            Style {
                opacity: 0.55,
                glow: true,
                edge: 0xffc8_780a,
                ..style
            },
        );
        check_tiles(&ghost);
        gpu::check(world, scene.size, "glow", &ghost, None);
        let mut zero = ghost;
        zero[1 + scene.wall.len()..].fill([0; 4]);
        gpu::check(world, scene.size, "zero", &zero, None);
    }
    if name == "near" {
        board(world, false);
    }
}

// Disjoint bodies leave four pixels empty. A narrow gap admits both
// contours. The leftmost ghost is wholly outside a viewport starting at x=16.
fn board(world: &World, mixed: bool) {
    let size = UVec2::new(64, 32);
    let len = 64 * 32 * 4;
    let mut scene = Scene {
        size,
        layers: vec![vec![[0; 3]; len]; 2],
        wall: vec![0; len],
    };
    let at = |x: usize, y: usize| (y * 64 + x) * 4;
    for y in 6..26 {
        for x in 4..16 {
            let a = at(x, y);
            scene.layers[0][a..a + 4].fill([0.5f32.to_bits(), 0xff10_10ff, 0]);
            let b = at(x + 16, y);
            scene.layers[1][b..b + 4].fill([0.25f32.to_bits(), 0xffff_3010, 0]);
        }
    }
    let style = Style {
        inner: 2,
        outer: 4,
        opacity: 0.5,
        glow: false,
        edge: 0xff30_30ff,
    };
    let mut rows = image(&scene, 4., style);
    let a = 1 + len + at(17, 16);
    // Crop at x=16 AFTER expansion. No main sample of owner 0 reaches
    // this viewport, so pre-culling without a guard would lose its edge.
    assert!(
        scene.layers[0]
            .as_chunks::<256>()
            .0
            .iter()
            .all(|r| r[16 * 4..].iter().all(|v| v[0] == 0))
    );
    assert_eq!(rows[a][3], OUTER);
    assert_eq!(rows[a + len][3], OUTER);
    if mixed {
        rows[0][3] = 1;
        for (name, plane) in [
            ("front", [0.75, 0.]),
            ("behind", [0.125, 0.]),
            ("tie", [0.5, 0.]),
            // At x=17.5 the pane passes through the red exterior,
            // splitting the four samples in the shared outline pixel.
            ("cross", [0.5 + 0.125 * (1. - 17.5 / 32.), 0.125]),
            ("overflow", [0.5, 0.]),
        ] {
            gpu::check(world, size, name, &rows, Some(plane));
        }
        return;
    }
    gpu::check(world, size, "ghosts", &rows, None);
    // At x=32 only expanded coverage can enter the next tile.
    for outer in [2, 3, 4] {
        let test = expand(&scene.layers[1], size, 4., Style { outer, ..style });
        assert_eq!(test[at(32, 16)][3], OUTER);
        assert_eq!(test[at(32 + usize::try_from(outer).unwrap(), 16)][3], 0);
        assert_eq!(test[at(17, 16)][3] == OUTER, outer >= 3);
    }
    let mut halo = scene.layers[1].clone();
    for hit in &mut halo {
        hit[2] = 0.1f32.to_bits();
    }
    let extended = expand(
        &halo,
        size,
        4.,
        Style {
            glow: true,
            ..style
        },
    );
    assert_eq!(extended[at(47, 16)][3], HALO);
    assert_eq!(extended[at(48, 16)][3], 0);
    // A five-unit front seed should have half the owner's opacity even
    // over a ten-unit surface or the rear part of its own body.
    for y in 6..26 {
        for x in 16..=17 {
            let i = at(x, y);
            scene.layers[1][i..i + 4].fill([0.25f32.to_bits(), 0xffff_3010, 0]);
        }
    }
    let mut front = scene.layers[0].clone();
    front[at(12, 16)..at(13, 16)].fill([0.25f32.to_bits(), 0xff10_10ff, 0]);
    let test = expand(&front, size, 2.5, style);
    for (x, kind) in [(12, INNER), (15, BODY), (17, OUTER)] {
        let hit = test[at(x, 16)];
        assert_eq!(
            (hit[0], hit[2], hit[3]),
            (0.5f32.to_bits(), 0.25f32.to_bits(), kind)
        );
    }
    scene.layers[0] = front;
    let faded = image(&scene, 2.5, style);
    gpu::check(world, size, "fade", &faded, None);
    let clear = image(&scene, 1., style);
    assert_eq!(clear[a], [0; 4]);
    assert_ne!(clear[a + len][0], 0);
    gpu::check(world, size, "gone", &clear, None);
}
