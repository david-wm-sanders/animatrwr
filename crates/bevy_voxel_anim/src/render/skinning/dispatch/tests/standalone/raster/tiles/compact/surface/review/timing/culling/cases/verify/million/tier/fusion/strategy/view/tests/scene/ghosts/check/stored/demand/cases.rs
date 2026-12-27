//! Run the real compositor with a frozen input. Detach the producer so
//! extra replay passes cannot inadvertently trigger another rasterisation.
use super::*;
use panes::place as stack_panes;

pub(super) fn enable(app: &mut App) {
    let world = app.sub_app_mut(RenderApp).world_mut();
    world.init_resource::<budget::Account>();
    world.init_resource::<Probe>();
}

pub(super) fn freeze(world: &World, id: Entity) -> Demand {
    if let Some(control) = world.get::<Stored>(id) {
        let states = &control.clouds[..control.positions.len()];
        Demand::freeze(world, states, control.pages.as_ref().unwrap().directory())
    } else {
        let pair = world.get::<Ghosts>(id).unwrap();
        let mut dir = Directory::new(EXTENT);
        for rank in 0..2 {
            dir.add(rank, URect::from_corners(UVec2::ZERO, EXTENT));
        }
        Demand::freeze(world, &pair.states, dir)
    }
}

pub(in super::super::super) fn compare(app: &mut App, cam: Entity, reference: &[u8], mixed: bool) {
    if app.sub_app(RenderApp).world().contains_resource::<Probe>() {
        replay(app, cam, reference, mixed, false);
    }
}

// The last case also destroys all reference allocations. Only the common
// camera, output and hardware fragment pool still need reservations.
fn replay(
    app: &mut App,
    cam: Entity,
    reference: &[u8],
    mixed: bool,
    retire: bool,
) -> Vec<[u32; 4]> {
    let id = render_id(app, cam);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let frozen = freeze(world, id);
    let cached = world.resource::<Probe>().cached;
    let device = world.resource::<RenderDevice>();
    let provider = if cached {
        ProviderView::new::<Cached>(device)
    } else {
        ProviderView::new::<Demand>(device)
    }
    .unwrap();
    let mut view = world.entity_mut(id);
    let previous = view.take::<ProviderView>().unwrap();
    let mut stored = view.take::<Stored>();
    let pair = view.take::<Ghosts>();
    let batching = view.take::<TileBatching>();
    view.insert((provider, frozen, TileBatching::default()));
    if cached {
        view.insert(Cached);
    }
    let _remaining = retire.then(|| {
        drop(stored.take().unwrap());
        let shared = &world.resource::<budget::Account>().shared;
        let demand = world.get::<Demand>(id).unwrap();
        assert_eq!(
            shared.current().0,
            demand.offsets.size() + demand.regions.size(),
            "only the directory should remain in the winner budget"
        );
        budget::Grant::new(
            shared,
            &world.resource::<RenderDevice>().limits(),
            EXTENT,
            [],
        )
        .unwrap()
    });
    let image = screenshot(app, cam);
    let world = app.sub_app(RenderApp).world();
    let frozen = world.get::<Demand>(id).unwrap();
    assert_eq!(frozen.mixed.load(Ordering::Relaxed), mixed);
    assert!(image == reference, "regenerated image differs from A");
    let mut trace = vec![];
    if mixed {
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
            Some(Ok(()))
        );
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        trace = words(gpu, frozen.trace.as_ref().unwrap());
        eprintln!("group_order,{}", groups::order_hash(&trace));
    }
    let mut view = app.sub_app_mut(RenderApp).world_mut().entity_mut(id);
    view.remove::<(Demand, Cached, ProviderView, TileBatching)>();
    if !retire {
        view.insert(previous);
        if let Some(s) = stored {
            view.insert(s);
        }
        if let Some(g) = pair {
            view.insert(g);
        }
        if let Some(b) = batching {
            view.insert(b);
        }
    }
    trace
}

#[test]
#[ignore = "Supervised sparse screen directory and all stored reference frames"]
fn verify_bevy_demand() {
    configured_case(setup_stored, |app| {
        enable(app);
        verify::exercise(app);
    });
}

#[test]
#[ignore = "Supervised moving, crossing, opaque depth and vanilla mixed fixtures"]
fn verify_bevy_demand_crossing() {
    configured_case(setup, |app| {
        enable(app);
        let cam = camera_pair(app);
        controls(app, cam);
        moving(app, cam);
        slope(app, cam);
        characters(app, cam);
    });
}

pub(super) fn position(app: &mut App, cam: Entity, poses: &[Vec3], z: f32) {
    app.world_mut().entity_mut(cam).insert(eye(z));
    let id = render_id(app, cam);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let mut stored = world.get_mut::<Stored>(id).unwrap();
    stored.positions = poses.to_vec();
    stored.reverse_bins = true;
}

#[test]
#[ignore = "Supervised transparent surface in front of a solid interior"]
fn verify_bevy_demand_alpha() {
    configured_case(setup_stored, |app| {
        enable(app);
        let cam = verify::arms(app, true);
        for z in [-12., 12.] {
            position(app, cam, &[Vec3::ZERO], z);
            app.update();
            let image = screenshot(app, cam);
            let expected = if z > 0. {
                Vec3::Y
            } else {
                Vec3::new(0.5, 0.5, 0.)
            };
            check_pixel(&image, 128 * 256 + 128, expected);
            replay(app, cam, &image, false, false);
        }
        // Also exercise transparent winners in the actual mixed compute path.
        pane(app, Transform::IDENTITY, AlphaMode::Blend);
        update_until(app, |a| {
            a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
        });
        for z in [12., -12.] {
            position(app, cam, &[Vec3::ZERO], z);
            app.update();
            let image = screenshot(app, cam);
            let expected = if z > 0. {
                Vec3::Y * 0.5
            } else {
                Vec3::new(0.5, 0.25, 0.)
            };
            check_pixel(&image, 128 * 256 + 128, expected);
            replay(app, cam, &image, true, false);
        }
    });
}

fn validate_trace(trace: &[[u32; 4]], clouds: usize, panes: usize) {
    let n = clouds + panes;
    let scans = if n > 8 { n.div_ceil(8) } else { 0 };
    let prefix = n.min(9);
    let [tests, selections, reads, meshes] = trace[0];
    assert_eq!(selections, count(prefix.min(clouds) + scans * clouds));
    assert_eq!(meshes, count(prefix.saturating_sub(clouds) + scans * panes));
    assert!(tests > 0 && reads > 0);
    let keys = &trace[1..=n];
    assert!(keys.windows(2).all(|p| p[0][..2] < p[1][..2]));
    for rank in 0..clouds {
        let key = keys.iter().find(|k| k[1] == count(rank)).unwrap();
        let rgb = if rank % 2 == 0 {
            [0x3800, 0x3800_0000]
        } else {
            [0, 0x3800_3800]
        };
        assert_eq!(key[2..], rgb);
    }
    assert_eq!(trace[n + 1], [0; 4]);
    eprintln!("demand_work,{clouds},{panes},{tests},{selections},{reads},{meshes}");
}

#[test]
#[ignore = "Supervised inline deep replay with varying cloud and mesh contributions"]
fn verify_bevy_demand_stacks() {
    configured_case(setup_stored, |app| {
        enable(app);
        let cam = verify::fixture(app);
        // Grant covers two panes. Allow for the additional 31 pairs of triangles.
        let _geometry = app
            .sub_app(RenderApp)
            .world()
            .resource::<budget::Account>()
            .shared
            .auxiliary(31 * 2 * 80)
            .unwrap();
        let pair = [Vec3::Z * 2., Vec3::NEG_Z * 2.];
        for (clouds, panes) in [
            (2, 1),
            (2, 6),
            (2, 7),
            (2, 8),
            (2, 9),
            (2, 10),
            (2, 14),
            (2, 17),
            (2, 33),
            (5, 30),
            (9, 26),
        ] {
            for z in [12., -12.] {
                let mut positions = vec![Vec3::ZERO; clouds];
                if clouds == 2 && !(z < 0. && matches!(panes, 7 | 14)) {
                    positions.copy_from_slice(&pair);
                }
                position(app, cam, &positions, z);
                let glass = stack_panes(app, cam, panes, z);
                app.update();
                let image = screenshot(app, cam);
                assert_eq!(
                    app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
                    Some(Ok(()))
                );
                let world = app.sub_app(RenderApp).world();
                let stored = world.get::<Stored>(render_id(app, cam)).unwrap();
                panes::oracle(
                    app,
                    cam,
                    panes,
                    &image,
                    &stored.clouds[..clouds],
                    &positions,
                );
                let retire = clouds == 9 && z < 0.;
                let trace = replay(app, cam, &image, true, retire);
                validate_trace(&trace, clouds, panes);
                let cached = app.sub_app(RenderApp).world().resource::<Probe>().cached;
                let side = panes::side();
                let split = groups::report(&trace, cached, Some((clouds, panes, side)));
                assert_eq!(split, side == 8 && clouds <= 8 && clouds + panes > 8);
                eprintln!("demand_stack,{clouds},{panes},{z},{}", blake3::hash(&image));
                for entity in glass {
                    app.world_mut().despawn(entity);
                }
            }
        }
    });
}

#[test]
#[ignore = "Supervised one-sided coverage and divergent replay in the same 8 px group"]
fn verify_bevy_demand_edges() {
    configured_case(setup_stored, |app| {
        enable(app);
        let cam = verify::fixture(app);
        let cached = app.sub_app(RenderApp).world().resource::<Probe>().cached;
        pane(app, Transform::IDENTITY, AlphaMode::Blend);
        update_until(app, |a| {
            a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
        });
        for z in [12_f32, -12.] {
            // Seven coincident arms plus glass fit exactly. Move the last
            // arm across the group so only part of it needs another scan.
            let mut split = false;
            let mut ink_only = 0;
            let mut positions = [Vec3::ZERO; 8];
            for step in 0..=12_u8 {
                positions[7].x = -z.signum() * (1. + f32::from(step) / 8.);
                position(app, cam, &positions, z);
                app.update();
                let reference = screenshot(app, cam);
                ink_only += verify::full_glass(app, cam, &reference);
                let trace = replay(app, cam, &reference, true, false);
                split |= groups::report(&trace, cached, None);
                eprintln!("edge,{z},{step},{}", blake3::hash(&reference));
            }
            assert!(ink_only > 0, "missing ink-only coverage in mixed resolve");
            assert!(split, "no group crossed the eight-key threshold");

            // Force real nonempty hits on the viewport boundary, then
            // render glass alone over the same tile addresses.
            for x in [-4., 4.] {
                position(app, cam, &[Vec3::X * x], z);
                app.update();
                let reference = screenshot(app, cam);
                verify::full_glass(app, cam, &reference);
                let edge = if x * z < 0. { 0 } else { 255 };
                assert!(
                    reference
                        .as_chunks::<1024>()
                        .0
                        .iter()
                        .any(|row| row[edge * 4] != 0)
                );
                replay(app, cam, &reference, true, false);
            }
            position(app, cam, &[], z);
            app.update();
            let reference = screenshot(app, cam);
            verify::full_glass(app, cam, &reference);
            let trace = replay(app, cam, &reference, true, false);
            assert!(!groups::report(&trace, cached, Some((0, 1, 256))));
        }
    });
}
