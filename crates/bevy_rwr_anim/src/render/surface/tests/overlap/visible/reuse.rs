//! Keep a second character alive so replacement reuses a hole in the
//! character table and changes the surviving character's centre range.
use super::{super::compute::palette, *};
use crate::{PointAllocation, components::PendingVoxelCharacter, plugin_tests};
use std::ops::Range;

pub(super) struct Binding {
    pub(super) draw: Entity,
    pub(super) slot: u32,
    pub(super) points: PointAllocation,
    centres: Range<u32>,
}

pub(super) fn binding(app: &App, actor: Entity) -> Binding {
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let &(draw, _) = route
        .draws
        .iter()
        .find(|(draw, _)| root(app.world(), world, *draw) == actor)
        .unwrap();
    let (slot, row, _) = world
        .resource::<CloudInstanceTable>()
        .ready_row(draw)
        .unwrap();
    let points = world.get::<BillboardBuffers>(draw).unwrap().points.clone();
    let (_, ranges) = world.resource::<SkinningScratch>().posed_centres().unwrap();
    let centres = ranges[slot as usize].clone();
    assert_eq!(row.point_offset, points.point_offset());
    assert_eq!(centres.len(), points.point_count());
    Binding {
        draw,
        slot,
        points,
        centres,
    }
}

// The CPU palette uses the actor's skin matrices, never GPU centre offsets.
// Different sweep positions make even the identical lower arms distinguishable.
fn sweep(progress: f32) -> SurfaceFade {
    SurfaceFade::Sweep {
        progress,
        bottom: 0.,
        top: 4.,
        width: 8.,
        padding: 0.,
    }
}

fn check_winners(samples: &[[u32; 4]], retained: u32, expected: &[[Vec4; 2]]) {
    assert!(
        (retained as usize) < expected.len(),
        "must exercise compaction"
    );
    let mut layers = [false; 2];
    let mut tip = false;
    for &[depth, colour, alpha, owner] in samples {
        if depth == (-1f32).to_bits() {
            continue;
        }
        let id = owner
            .checked_sub(1)
            .expect("occupied sample needs an owner");
        let point = (id >> 1) as usize;
        let layer = (id & 1) as usize;
        let rgba = expected[point][layer];
        let rgb = Vec4::from_array(colour.to_le_bytes().map(f32::from)).truncate() / 255.;
        assert!(
            rgb.abs_diff_eq(rgba.truncate(), 1e-6),
            "colour at point {point}"
        );
        assert!(
            (f32::from_bits(alpha) - rgba.w).abs() < 1e-5,
            "opacity at point {point}"
        );
        layers[layer] = true;
        tip |= point == expected.len() - 1;
    }
    assert_eq!(layers, [true, true]);
    assert!(tip, "the moving tip must contribute a sample");
}

#[test]
#[ignore = "requires High with 4x MSAA"]
fn recycled_slot_preserves_independent_winners() {
    let mut app = high();
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 60.));
    super::super::trial_camera(&mut app, camera);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(plugin_tests::clips());
    let mut short = plugin_tests::arm();
    short.points.pop();
    short.point_count = short.points.len();
    for p in &mut short.points {
        p.color = LinearRgba::RED;
    }
    let short = app.world_mut().resource_mut::<Assets<_>>().add(short);
    let old = owners::spawn(&mut app, short, clips.clone(), "swing", 0.);
    app.world_mut()
        .entity_mut(old)
        .insert(Effect(SurfaceFade::Uniform(0.125)));
    begin(&mut app, camera, 1);
    let previous = binding(&app, old);

    let shared = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(plugin_tests::arm());
    let steady = owners::spawn(&mut app, shared.clone(), clips.clone(), "swing", -0.5);
    app.world_mut()
        .entity_mut(steady)
        .insert(Effect(sweep(0.45)));
    wait(&mut app, 2);
    let before = binding(&app, steady);
    let compositor = Compositor::new(&app);
    compositor.render(&app, false, |_| {});

    app.world_mut().despawn(old);
    wait(&mut app, 1);
    let gap = binding(&app, steady);
    assert_eq!(gap.slot, before.slot);
    assert_ne!(gap.centres, before.centres);
    let bent = owners::spawn(&mut app, shared.clone(), clips, "swing", 0.5);
    app.world_mut()
        .get_mut::<PendingVoxelCharacter>(bent)
        .unwrap()
        .time = 1.;
    app.world_mut().entity_mut(bent).insert(Effect(sweep(0.65)));
    wait(&mut app, 2);
    let current = binding(&app, bent);
    let survivor = binding(&app, steady);
    assert_ne!(previous.draw, current.draw);
    assert_eq!(previous.slot, current.slot);
    assert_ne!(
        previous.points.point_offset(),
        current.points.point_offset()
    );
    assert_eq!(current.points, survivor.points);
    assert_eq!(before.draw, survivor.draw);
    assert_eq!(before.slot, survivor.slot);
    assert_ne!(before.centres, survivor.centres);
    assert_eq!(current.centres.end, survivor.centres.start);
    // At equal sweep progress, using the wrong pose must alter tip opacity.
    let tip_alpha = |actor| {
        let main = app.world();
        let model = main
            .resource::<Assets<VoxelModelAsset>>()
            .get(&shared)
            .unwrap();
        palette(main, model, actor, sweep(0.5)).last().unwrap()[0].w
    };
    assert!(tip_alpha(bent) > tip_alpha(steady));

    let check = |app: &App, reverse| {
        let main = app.world();
        let model = main
            .resource::<Assets<VoxelModelAsset>>()
            .get(&shared)
            .unwrap();
        let mut visited = Vec::new();
        let image = compositor.inspect(
            app,
            reverse,
            |draw, samples, retained| {
                visited.push(draw);
                let (actor, fade) = if draw == current.draw {
                    (bent, sweep(0.65))
                } else {
                    assert_eq!(draw, survivor.draw);
                    (steady, sweep(0.45))
                };
                check_winners(samples, retained, &palette(main, model, actor, fade));
            },
            |lanes| assert!(lanes.iter().flatten().any(|lane| lane.owners[1] == 2)),
        );
        (image, visited)
    };
    let (forward, mut order) = check(&app, false);
    app.update();
    let (reverse, reversed) = check(&app, true);
    assert_eq!(order.len(), 2);
    assert_ne!(order[0], order[1]);
    order.reverse();
    assert_eq!(order, reversed);
    identical(&forward, &reverse);
}
