//! Compare private MSAA depth peels with independently linked sample lists.
//! Both use the same unlit double-sided triangles and an immutable opaque depth.
mod gpu;
mod resolve;
use super::*;
use crate::render::surface::tests::{
    oit::capture::{HEIGHT, LANES, Node, Pane, Reject, Stacks, WIDTH, X, Y, decode, unfold},
    transparency::{Hit, SAMPLES, Source, composite},
};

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
