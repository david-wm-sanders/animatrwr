//! Plan 47. Same ten LAB BENCH actors, camera and poses on both paths.
//! Each timing process changes only the fade range after opaque warm-up.
use super::*;
use bevy_msaa_oit::experimental::{ProviderView, retained_outputs};
use bevy_voxel_anim::{VoxelCameraFade, VoxelCameraFadeRange};
use gpu_benchmark::supervision;

const ACTORS: usize = 10;

fn scene(size: UVec2, trial: bool) -> (App, Entity, [Entity; ACTORS]) {
    let (mut app, cam, front, back) = arrange_pair(
        "soldier_cowboy_pink",
        start_configured(true, false, size, trial),
    );
    let world = app.world_mut();
    let mut models: Vec<_> = world
        .query::<(Entity, &VoxelModelRef)>()
        .iter(world)
        .filter(|(id, _)| *id != front && *id != back)
        .map(|(id, model)| (id, model.0.id()))
        .collect();
    let catalog = world.resource::<LoadedCatalog>();
    models.sort_by_cached_key(|(_, id)| {
        catalog
            .models
            .iter()
            .position(|(_, m)| m.id() == *id)
            .unwrap()
    });
    let mut actors = [front; ACTORS];
    actors[1] = back;
    for (slot, (id, _)) in actors[2..].iter_mut().zip(models) {
        *slot = id;
    }
    for (&id, (x, z)) in actors.iter().zip([
        (-4., 0.),
        (4., -30.),
        (-25., -60.),
        (25., -60.),
        (-18., -62.),
        (18., -62.),
        (-11., -64.),
        (11., -64.),
        (0., -66.),
        (110., -220.),
    ]) {
        world
            .entity_mut(id)
            .insert((Visibility::Inherited, Transform::from_xyz(x, 0., z)));
        let mut player = world.get_mut::<AnimationPlayer>(id).unwrap();
        player.playing = false;
        player.clip_name = "running".into();
        player.time = 0.2;
    }
    if let Projection::Perspective(p) = &mut *world.get_mut::<Projection>(cam).unwrap() {
        p.fov = 60_f32.to_radians();
    }
    world.entity_mut(cam).insert((
        Transform::from_xyz(0., 27.5, 100.),
        VoxelCameraFade,
        VoxelCameraFadeRange::default(),
    ));
    assert_eq!(world.get::<bevy_msaa_oit::MsaaOit>(cam).is_some(), trial);
    settle(&mut app, cam, ACTORS..=ACTORS);
    (app, cam, actors)
}

fn route(app: &App, cam: Entity, partial: usize, trial: bool) -> u64 {
    let status = app.world().resource::<VoxelRenderStatus>();
    let render = app.sub_app(RenderApp).world();
    let view = app.world().get::<RenderEntity>(cam).unwrap().id();
    assert_eq!(
        render.get::<ProviderView>(view).is_some(),
        trial && partial >= 2
    );
    if trial {
        assert_eq!(retained_outputs(render).count(), 0);
    }
    let fallback = !trial && partial >= 2;
    if let Some(r) = status.raster(cam) {
        assert_eq!(r.expected, ACTORS);
        if fallback {
            assert_eq!(r.fallback, Some(VoxelPath::ComputeDirect));
            assert_eq!(r.billboards, ACTORS);
            assert!(r.issue.is_some());
        } else {
            assert!(r.matches_request(), "{r:?}");
            assert_eq!(r.partial, partial);
        }
        r.frame
    } else {
        let r = status.view(cam).unwrap();
        assert_eq!((r.expected, r.submitted()), (ACTORS, ACTORS));
        assert_eq!(status.standard(cam), !fallback);
        // On fallback the opaque remainder still draws indirectly, without compaction.
        assert_eq!(r.compute as usize, partial, "{r:?}");
        assert_eq!(r.compacted, if fallback { 0 } else { r.indirect });
        assert_eq!(r.vertex, 0);
        r.frame
    }
}

#[test]
#[ignore = "supervised single-workload release viewer comparison on vanilla"]
fn cost() {
    let label = env::var("RWR_GPU_CASE").unwrap();
    let [mode, height, path, count] = label.split('-').collect::<Vec<_>>().try_into().unwrap();
    assert_eq!(mode, profile());
    let size = match height {
        "1080" => HD,
        "2160" => HD * 2,
        _ => panic!("unknown height"),
    };
    assert!(matches!(path, "control" | "trial"));
    let trial = path == "trial";
    let partial = count.parse().unwrap();
    let opaque = match partial {
        0 => 60.,
        1 => 115.,
        2 => 145.,
        9 => 225.,
        _ => panic!("unknown overlap"),
    };
    let (mut app, cam, _) = scene(size, trial);
    for _ in 0..20 {
        app.update();
    }
    route(&app, cam, 0, trial);
    let base = allocated(&app);
    supervision::admit(&mut app, "enter").unwrap();
    app.world_mut()
        .entity_mut(cam)
        .insert(VoxelCameraFadeRange::new(0., opaque).unwrap());
    let clock = Instant::now();
    app.update();
    let entry = clock.elapsed().as_secs_f64() * 1000.;
    let first = allocated(&app);
    // Render status reaches the main world one update after submission.
    app.update();
    if (mode == "ultra" && partial == 1) || (trial && partial >= 2) {
        route(&app, cam, partial, trial);
    }
    for _ in 1..30 {
        app.update();
    }
    let mut prior = route(&app, cam, partial, trial);
    let steady = allocated(&app);
    supervision::admit_timing(&mut app, &label).unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let start = gpu_benchmark::completed(&app);
    let mut times = [0.; 121];
    for ms in &mut times {
        let clock = Instant::now();
        app.update();
        *ms = clock.elapsed().as_secs_f64() * 1000.;
        let frame = route(&app, cam, partial, trial);
        assert_eq!(frame, prior + 1);
        prior = frame;
    }
    supervision::boundary(&mut app, "after").unwrap();
    assert_eq!(gpu_benchmark::completed(&app) - start, 121);
    times.sort_by(f64::total_cmp);
    eprintln!(
        "timing,{label},{entry:.4},{:.4},{:.4},{base},{first},{steady}",
        times[60], times[114]
    );
}

#[test]
#[ignore = "supervised Ultra 4K single-fade entry, reversal and capture"]
fn solo() {
    assert_eq!(profile(), "ultra");
    let trial = match env::var("RWR_GPU_CASE").unwrap().as_str() {
        "ultra-solo-control" => false,
        "ultra-solo-trial" => true,
        _ => panic!("unknown single-fade case"),
    };
    let (mut app, cam, actors) = scene(HD * 2, trial);
    app.world_mut()
        .entity_mut(actors[0])
        .insert(bevy_voxel_anim::VoxelSelectionGlow::default());
    for _ in 0..20 {
        app.update();
    }
    supervision::admit_timing(&mut app, "solo").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let transitions = [(1, 115.), (0, 60.), (1, 115.)];
    let overlap = trial.then_some([(2, 145.), (1, 115.)]);
    for (partial, end) in transitions.into_iter().chain(overlap.into_iter().flatten()) {
        app.world_mut()
            .entity_mut(cam)
            .insert(VoxelCameraFadeRange::new(0., end).unwrap());
        app.update();
        // Status for the entry frame is published on the next update.
        app.update();
        route(&app, cam, partial, trial);
    }
    frame_at(&mut app, cam, "solo", ACTORS, HD * 2);
    supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised 4K crowd zoom, rejection and return with selection glow"]
fn zoom() {
    use bevy_voxel_anim::{VoxelCount, VoxelSelectionGlow, diagnostics::VisibilityReading};
    let (mut app, cam, actors) = scene(HD * 2, true);
    let high = profile() == "high";
    let world = app.world_mut();
    let opaque = world.get::<VoxelCount>(actors[9]).unwrap().0;
    if high {
        world.resource_mut::<VisibilityDiagnostics>().mode = VisibilityMode::Counts;
    }
    world
        .entity_mut(actors[0])
        .insert(VoxelSelectionGlow::default());
    let initial = actors.map(|id| *world.get::<Transform>(id).unwrap());
    world
        .entity_mut(cam)
        .insert(VoxelCameraFadeRange::new(0., 225.).unwrap());
    supervision::admit_timing(&mut app, "zoom").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for distance in [100_u16, 80, 100, 10, 100] {
        // Move the nine foreground actors together for the binding pressure case.
        // Keep the opaque actor in sight for F7 throughout the sweep.
        for (&id, mut t) in actors[..9].iter().zip(initial) {
            if distance == 10 {
                t = Transform::from_xyz(0., 0., 90.);
            } else {
                t.translation.z += 100. - f32::from(distance);
            }
            app.world_mut().entity_mut(id).insert(t);
        }
        app.update();
        let entry = allocated(&app);
        for _ in 0..24 {
            app.update();
        }
        let status = app.world().resource::<VoxelRenderStatus>();
        eprintln!(
            "zoom,{distance},{entry},{},view={:?},raster={:?}",
            allocated(&app),
            status.view(cam),
            status.raster(cam)
        );
        if distance == 10 {
            if let Some(r) = status.raster(cam) {
                assert!(
                    matches!(
                        r.issue,
                        Some(
                            bevy_voxel_anim::VoxelRasterIssue::Binding
                                | bevy_voxel_anim::VoxelRasterIssue::Budget
                        )
                    ),
                    "{r:?}"
                );
            }
            route(&app, cam, 9, false);
        } else {
            route(&app, cam, 9, true);
            if high {
                let reading = app.world().resource::<VisibilityDiagnostics>().reading;
                assert!(
                    matches!(reading, VisibilityReading::Sample { submitted, retained } if submitted as usize == opaque && retained > 0 && retained <= submitted),
                    "{reading:?}"
                );
            }
        }
    }
    app.world_mut().entity_mut(cam).remove::<VoxelCameraFade>();
    settle(&mut app, cam, ACTORS..=ACTORS);
    route(&app, cam, 0, true);
    supervision::boundary(&mut app, "after").unwrap();
}
