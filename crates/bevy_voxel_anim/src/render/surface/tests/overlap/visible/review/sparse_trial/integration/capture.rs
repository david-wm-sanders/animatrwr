//! Compare private MSAA depth peels with independently linked sample lists.
//! Both use the same unlit double-sided triangles and an immutable opaque depth.
mod gpu;
mod resolve;
use super::*;
use crate::render::surface::tests::transparency::{Hit, SAMPLES, Source, composite};

const X: u32 = 96;
const Y: u32 = 124;
const WIDTH: u32 = 64;
const HEIGHT: u32 = 8;
const LANES: usize = (WIDTH * HEIGHT * 4) as usize;
const LIMIT: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Pane {
    corners: [[f32; 4]; 4],
    colour: [f32; 4],
}

impl Pane {
    // The projected depth of a planar rectangle is affine in screen x.
    // Restrict the analytical tilted wall to the original probe region.
    fn new(bounds: Rect, depths: [f32; 2], colour: Vec4) -> Self {
        let corners = [
            bounds.min,
            Vec2::new(bounds.max.x, bounds.min.y),
            Vec2::new(bounds.min.x, bounds.max.y),
            bounds.max,
        ];
        let corners = std::array::from_fn(|i| {
            let xy =
                (corners[i] / UVec2::splat(SIZE).as_vec2() * 2. - Vec2::ONE) * Vec2::new(1., -1.);
            [xy.x, xy.y, depths[i % 2], 1.]
        });
        Self {
            corners,
            colour: colour.to_array(),
        }
    }

    fn full(depths: [f32; 2], rgb: Vec3) -> Self {
        let origin = UVec2::new(X, Y).as_vec2();
        Self::new(
            Rect::from_corners(origin, origin + UVec2::new(WIDTH, HEIGHT).as_vec2()),
            depths,
            rgb.extend(0.5),
        )
    }

    fn hit(self, draw: u32, xy: Vec2, opaque: f32) -> Option<Hit> {
        let screen =
            |p: [f32; 4]| (Vec2::new(p[0], -p[1]) + Vec2::ONE) * UVec2::splat(SIZE).as_vec2() * 0.5;
        let uv =
            (xy - screen(self.corners[0])) / (screen(self.corners[3]) - screen(self.corners[0]));
        let colour = Vec4::from_array(self.colour);
        if uv.min_element() < 0. || uv.max_element() >= 1. || colour.w == 0. {
            return None;
        }
        // Keep equal-depth panes exactly constant, including on primitive seams.
        let depth = self.corners[0][2] + (self.corners[1][2] - self.corners[0][2]) * uv.x;
        // The upper-left triangle excludes its bottom-right diagonal.
        let source = Source::Mesh(draw, u32::from(uv.x + uv.y >= 1.));
        (depth >= opaque).then(|| Hit::new(source, depth, colour.truncate(), colour.w))
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Node {
    rgba: [f32; 4],
    depth: f32,
    key: u32,
    next: u32,
    pad: u32,
}

impl Node {
    fn hit(self) -> Hit {
        let id = self.key.checked_sub(1).unwrap();
        Hit {
            source: Source::Mesh(id / 2, id % 2),
            depth: self.depth,
            rgba: Vec4::from_array(self.rgba),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Reject {
    Pool,
    Link,
    Truncated,
    ExtraPeel,
}

type Stacks = Vec<Vec<Hit>>;

fn decode(heads: &[u32], nodes: &[Node]) -> Result<Stacks, Reject> {
    let (&count, heads) = heads.split_first().unwrap();
    if count as usize > nodes.len() {
        return Err(Reject::Pool);
    }
    let mut seen = vec![false; count as usize];
    let mut stacks = Vec::with_capacity(heads.len());
    for &head in heads {
        let mut link = head;
        let mut stack = Vec::new();
        while link != 0 {
            let index = (link - 1) as usize;
            if index >= seen.len() || std::mem::replace(&mut seen[index], true) {
                return Err(Reject::Link);
            }
            if stack.len() == LIMIT {
                return Err(Reject::Truncated);
            }
            let node = nodes[index];
            stack.push(node.hit());
            link = node.next;
        }
        stacks.push(stack);
    }
    if seen.contains(&false) {
        return Err(Reject::Link);
    }
    Ok(stacks)
}

fn unfold(layers: &[Vec<Node>]) -> Result<Stacks, Reject> {
    let (extra, layers) = layers.split_last().unwrap();
    if extra.iter().any(|n| n.key != 0) {
        return Err(Reject::ExtraPeel);
    }
    let mut stacks = vec![Vec::new(); LANES];
    for layer in layers {
        for (stack, node) in stacks.iter_mut().zip(layer) {
            if node.key != 0 {
                assert!(
                    stack
                        .last()
                        .is_none_or(|last: &Hit| last.depth > node.depth)
                );
                stack.push(node.hit());
            }
        }
    }
    Ok(stacks)
}

#[test]
fn reject_corrupt_or_incomplete_capture() {
    let one = Node {
        key: 1,
        ..default()
    };
    assert_eq!(decode(&[1, 2], &[one]).unwrap_err(), Reject::Link);
    assert_eq!(decode(&[1, 1, 1], &[one]).unwrap_err(), Reject::Link);
    assert_eq!(decode(&[1, 0], &[one]).unwrap_err(), Reject::Link);
    assert_eq!(
        decode(&[1, 1], &[Node { next: 1, ..one }]).unwrap_err(),
        Reject::Link
    );
    assert_eq!(decode(&[2, 1], &[one]).unwrap_err(), Reject::Pool);
}

#[test]
fn validate_capture_shader() {
    let module = naga::front::wgsl::parse_str(include_str!("capture/capture.wgsl")).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

fn check(name: &str, panes: &[Pane], opaque: f32, stacks: Stacks) {
    let mut count = 0;
    assert_eq!(stacks.len(), LANES);
    for (i, mut stack) in stacks.into_iter().enumerate() {
        let p = u32::try_from(i / 4).unwrap();
        let xy = UVec2::new(X + p % WIDTH, Y + p / WIDTH).as_vec2() + SAMPLES[i % 4];
        let mut expected: Vec<_> = panes
            .iter()
            .enumerate()
            .filter_map(|(j, pane)| pane.hit(u32::try_from(j).unwrap(), xy, opaque))
            .collect();
        let scene = Vec3::Y.extend(1.);
        let want = composite(scene, opaque, &mut expected);
        let got = composite(scene, opaque, &mut stack);
        assert_eq!(
            stack.len(),
            expected.len(),
            "{name} {xy:?} {stack:?} vs {expected:?}"
        );
        for (a, b) in stack.iter().zip(&expected) {
            assert_eq!(a.source, b.source, "{name} {xy:?}");
            assert!(
                (a.depth - b.depth).abs() < 1e-6,
                "{name} {xy:?} {a:?} {b:?}"
            );
            assert_eq!(a.rgba, b.rgba);
        }
        assert!(got.abs_diff_eq(want, 1e-6));
        count += stack.len();
    }
    eprintln!("fragments,{name},covered={count},lanes={LANES}");
}

fn compare(trial: &gpu::Trial, name: &str, panes: &[Pane], opaque: f32, peel: bool) {
    let scene = trial.scene(panes, opaque);
    let mut order: Vec<_> = (0..u32::try_from(panes.len()).unwrap()).collect();
    if peel {
        let layers = trial.layers(&scene, &order, panes.len());
        check(name, panes, opaque, unfold(&layers).unwrap());
    }
    for _ in 0..2 {
        let (heads, nodes) = trial.lists(&scene, &order, LANES * panes.len());
        check(name, panes, opaque, decode(&heads, &nodes).unwrap());
        order.reverse();
    }
}

fn limits(trial: &gpu::Trial) {
    let panes: Vec<_> = (1_u8..=9)
        .map(|i| Pane::full([f32::from(i) / 16.; 2], Vec3::X))
        .collect();
    let scene = trial.scene(&panes, 0.);
    let order: Vec<_> = (0..9).collect();
    let layers = trial.layers(&scene, &order, 8);
    assert_eq!(unfold(&layers).unwrap_err(), Reject::ExtraPeel);
    let (heads, nodes) = trial.lists(&scene, &order, LANES * 9);
    assert_eq!(decode(&heads, &nodes).unwrap_err(), Reject::Truncated);
    let (heads, nodes) = trial.lists(&scene, &order, 1);
    assert_eq!(heads[0] as usize, LANES * 9);
    assert_eq!(decode(&heads, &nodes).unwrap_err(), Reject::Pool);
    for count in [1, 2, 4, 8] {
        compare(trial, "separated", &panes[..count], 0., true);
        eprintln!(
            "separated,layers={count},peel_draws={},list_draws={count}",
            count * (count + 1)
        );
    }
}

#[test]
#[ignore = "requires a supervised headless 4x GPU"]
fn mesh_fragments() {
    let label = supervised_case();
    assert_eq!(label, "capture");
    let mut app = setup(Path::Medium, false);
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    supervision::admit(&mut app, &label).unwrap();
    app.update();
    let clip = app.world().get::<Camera>(camera).unwrap().clip_from_view();
    let trial = gpu::Trial::new(app.sub_app(RenderApp).world());
    for z in [12., -12.] {
        let eye = Transform::from_xyz(0., 1., z).looking_at(Vec3::Y, Vec3::Y);
        let depths = [96., 160.].map(|x| reference::wall_depth(clip, eye, Vec2::new(x, 128.)));
        compare(&trial, "tilt", &[Pane::full(depths, Vec3::ZERO)], 0., true);
    }
    let cross = [
        Pane::new(
            Rect::new(128., 128., 129., 129.),
            [0., 1.],
            Vec3::X.extend(0.5),
        ),
        Pane::new(
            Rect::new(128., 128., 129., 128.5),
            [1., 0.],
            Vec3::Z.extend(0.5),
        ),
    ];
    compare(&trial, "subpixel", &cross, 0., true);
    compare(&trial, "opaque", &cross, 0.5, true);
    let slope = Pane::full([0.125, 0.875], Vec3::X);
    let mut clear = slope;
    clear.colour[3] = 0.;
    compare(
        &trial,
        "crossing",
        &[slope, Pane::full([0.875, 0.125], Vec3::Z), clear],
        0.,
        true,
    );
    // Equal depths cannot be separated by a strict depth peel.
    compare(
        &trial,
        "tie",
        &[slope, Pane::full([0.125, 0.875], Vec3::Z)],
        0.,
        false,
    );
    limits(&trial);
    driver::summary(&mut app, &label).unwrap();
}
