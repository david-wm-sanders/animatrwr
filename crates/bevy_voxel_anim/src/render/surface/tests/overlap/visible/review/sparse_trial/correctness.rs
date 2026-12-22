//! Check the resolved blend as well as the independent winners at a grazing edge.
use super::*;

const SIZE_ODD: UVec2 = UVec2::new(513, 387);

pub(super) fn compare_half_opacity(app: &mut App, camera: Entity) -> Evidence {
    let capacity = calibrate(app, 8);
    let mut dense = fixture(app, Scan::Full, None);
    dense.fades.fill(SurfaceFade::Uniform(0.5));
    let reference = capture(app, camera, dense, false);
    for compact in [false, true] {
        let mut tiled = fixture(app, Scan::Masked16, Some((8, capacity)));
        tiled.scissor = Some(tiled.layout.bounds());
        tiled.fades.fill(SurfaceFade::Uniform(0.5));
        tiled.layout.pages.reverse();
        let candidate = capture(app, camera, tiled, compact);
        verify(&reference, &candidate, 8);
    }
    motion::compare_overlay(app, &reference);
    reference
}

// The odd viewport puts the shared edge through the centre of a pixel.
// A half-transparent surface contributes 0.5 alone or 0.75 with its peer.
fn centre_overlap(frame: &Evidence, tied: bool) -> usize {
    let UVec2 { x, y } = SIZE_ODD / 2;
    let pixel = (y * SIZE_ODD.x + x) as usize;
    let mut shared = 0;
    for lane in 0..4 {
        let mut colours = Vec::new();
        for &[x0, y0, x1, y1, _, _, base, _] in &frame.layout.words {
            if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
                continue;
            }
            let first = base + 4 * ((y - y0) * (x1 - x0) + x - x0);
            let [depth, colour, _, owner] = frame.winners[first as usize + lane];
            if depth != (-1_f32).to_bits() {
                assert_eq!(
                    owner & 1,
                    u32::from(tied),
                    "expected main at tie, outline at edge"
                );
                colours.push(colour);
            }
        }
        let offset = 8 * (4 * pixel + lane);
        let rgba = [0, 2, 4, 6].map(|i| {
            let at = offset + i;
            half::f16::from_bits(u16::from_le_bytes([
                frame.overlay[at],
                frame.overlay[at + 1],
            ]))
            .to_f32()
        });
        assert_eq!(
            rgba[3].to_bits(),
            [0_f32, 0.5, 0.75][colours.len()].to_bits()
        );
        if colours.len() == 2 {
            shared += 1;
            if tied {
                // At equal depth the later instance in the original draw order wins.
                assert_ne!(colours[0], colours[1]);
                let front_red = colours[1] & 255 == 255;
                let expected = if front_red {
                    [0.5, 0., 0.25, 0.75]
                } else {
                    [0.25, 0., 0.5, 0.75]
                };
                assert_eq!(rgba.map(f32::to_bits), expected.map(f32::to_bits));
            }
        }
    }
    shared
}

pub(super) fn coloured_arms() -> (App, Entity, [Entity; 2]) {
    spawn_arms(setup(Path::Trial, false))
}

pub(super) fn spawn_arms(mut app: App) -> (App, Entity, [Entity; 2]) {
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let actors = [LinearRgba::RED, LinearRgba::BLUE].map(|colour| {
        let mut arm = crate::plugin_tests::arm();
        for point in &mut arm.points {
            point.color = colour;
        }
        let model = app.world_mut().resource_mut::<Assets<_>>().add(arm);
        owners::spawn(&mut app, model, clips.clone(), "swing", 0.)
    });
    ready(&mut app, Path::Trial, camera, 2);
    (app, camera, actors)
}

#[test]
#[ignore = "requires supervision, High and a linear 4x MSAA camera"]
fn grazing_outlines_and_ties() {
    let label = supervised_case();
    assert_eq!(label, "grazing");
    let (mut app, camera, actors) = coloured_arms();
    resize_view(&mut app, camera, SIZE_ODD);
    supervision::admit(&mut app, &label).unwrap();
    let tied = compare_half_opacity(&mut app, camera);
    assert_eq!(tied.layout.pages.len(), 2);
    assert_eq!(centre_overlap(&tied, true), 4);

    // Outer voxel centres are 1.89 units apart. At width 1.9 the two
    // outlines intersect over a strip narrower than a single pixel.
    let shared = [0.1, 0.2, 0.35].map(|offset| {
        for (actor, x) in actors.into_iter().zip([-1.945, 1.945]) {
            let world = app.world_mut();
            world.get_mut::<Transform>(actor).unwrap().translation.x = x;
            let draw = world.get::<Children>(actor).unwrap()[0];
            world
                .get_mut::<crate::SkinnedUniforms>(draw)
                .unwrap()
                .outline_offset = offset;
        }
        app.update();
        centre_overlap(&compare_half_opacity(&mut app, camera), false)
    });
    eprintln!("shared centre samples: {shared:?}");
    assert!(matches!(shared, [0, 1..=3, 4]));
    driver::summary(&mut app, &label).unwrap();
}
