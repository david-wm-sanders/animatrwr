//! The fixtures freeze a complete extraction until every comparison finishes.
use super::*;

#[test]
#[ignore = "requires supervision, High and a linear 4x MSAA camera"]
fn compact_order_parity() {
    let label = supervised_case();
    let count = match label.as_str() {
        "order,pair" => 2,
        "order,four" => 4,
        "order,stack" => 32,
        _ => panic!("use order,pair, order,four or order,stack"),
    };
    let mut app = setup(Path::Trial, false);
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    app.update();
    // Force two different point buffers with matching local point indices.
    app.world_mut()
        .resource_mut::<bevy_animated_pointclouds::CloudPages<crate::RwrLayout>>()
        .pool
        .configure_renderer(256, 256);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let models = [LinearRgba::RED, LinearRgba::BLUE].map(|colour| {
        let mut model = crate::plugin_tests::arm();
        for p in &mut model.points {
            p.color = colour;
        }
        app.world_mut().resource_mut::<Assets<_>>().add(model)
    });
    let actors = (0..count)
        .map(|i| {
            let actor = owners::spawn(&mut app, models[i % 2].clone(), clips.clone(), "swing", 0.);
            if count == 4 {
                app.world_mut()
                    .get_mut::<crate::components::PendingVoxelCharacter>(actor)
                    .unwrap()
                    .transform
                    .translation
                    .z = [0.2, -0.1, 0.1, -0.2][i];
            }
            actor
        })
        .collect::<Vec<_>>();
    ready(&mut app, Path::Trial, camera, count);
    supervision::admit(&mut app, &label).unwrap();
    let first = reuse::binding(&app, actors[0]);
    let other = reuse::binding(&app, actors[1]);
    assert_ne!(first.points.id(), other.points.id());
    assert_eq!(first.points.point_offset(), other.points.point_offset());
    let fades = vec![SurfaceFade::Uniform(if count == 32 { 1. / 32. } else { 0.5 }); count];
    let baseline = compare(&app, &fades, true);
    if count == 4 {
        app.world_mut().despawn(actors[3]);
        wait(&mut app, 3);
        compare(&app, &fades[..3], true);
    }
    if count == 2 {
        // Equal geometry puts both main and outline winners at exact ties.
        // A zero-alpha front still owns its samples and hides its own interior.
        let clear = compare(
            &app,
            &[SurfaceFade::Uniform(0.5), SurfaceFade::Uniform(0.)],
            true,
        );
        assert_ne!(baseline, clear);
        app.world_mut().despawn(actors[0]);
        wait(&mut app, 1);
        let replacement = owners::spawn(&mut app, models[1].clone(), clips, "swing", 0.);
        wait(&mut app, 2);
        let current = reuse::binding(&app, replacement);
        assert_eq!(first.slot, current.slot);
        assert_ne!(first.points.id(), current.points.id());
        let plain = compare(&app, &fades, true);
        let child = app.world().get::<Children>(replacement).unwrap()[0];
        app.world_mut()
            .entity_mut(child)
            .insert(crate::BoneColorOverride(true));
        app.update();
        let coloured = compare(&app, &fades, true);
        assert_ne!(plain, coloured);
    }
    driver::summary(&mut app, &label).unwrap();
}

// Verify that the chosen geometry exercises the intended sorting path.
// Each logical block has at most one mask per draw.
pub(super) fn check_stack(winners: &stream::Samples, draws: usize) {
    let mut blocks = std::collections::BTreeMap::new();
    for ([_, y, x], mask) in winners.masks() {
        let (n, common) = blocks.entry((y, x)).or_insert((0, u64::MAX));
        *common &= mask;
        *n += 1;
        if *n == draws && *common != 0 {
            assert!(draws != 2 || winners.tie, "expected an exact depth tie");
            return;
        }
    }
    panic!("no sample covered by all {draws} surfaces");
}
