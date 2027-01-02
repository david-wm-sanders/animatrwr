//! Plan 25, 9.6B.3F. Drive the actual viewer offscreen and accept only
//! fresh Standard composites throughout each readback, including the grid.
mod fades;
mod sweep;

use super::*;
use crate::plugins::viewer::catalog::{CatalogSelection, activate_external_model};
use bevy::ecs::system::RunSystemOnce;
use bevy_voxel_anim::{VoxelRasterBudget, components::VoxelModelRef};
use rwr_catalog::integration::LoadedCatalog;

fn host(external: bool) -> (App, Entity) {
    start_view(external, true)
}
fn start_view(external: bool, timed: bool) -> (App, Entity) {
    start_sized(external, timed, SIZE)
}
fn start_sized(external: bool, timed: bool, size: UVec2) -> (App, Entity) {
    start_configured(external, timed, size, true)
}
fn start_configured(external: bool, timed: bool, size: UVec2, oit_fades: bool) -> (App, Entity) {
    let mut app = App::new();
    if !oit_fades {
        app.insert_resource(crate::plugins::viewer::DisableOitFades);
    }
    if external {
        let root = PathBuf::from(env::var_os("RWR_DIR").expect("set RWR_DIR"));
        rwr_catalog::integration::configure_rwr_source(&mut app, Some(&root));
        app.insert_resource(ViewerStartup {
            model: Some("soldier_cowboy_pink".into()),
            animation: Some("running".into()),
            time: 0.2,
            paused: true,
        });
    }
    let prefs = match profile().as_str() {
        "high" | "classic" => VoxelRenderPreferences::compacted(),
        "main" if cfg!(feature = "visibility-probe") => {
            VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default())
        }
        "ultra" | "medium" | "rings" => {
            VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default())
        }
        _ => panic!("unknown test profile"),
    };
    if matches!(profile().as_str(), "ultra" | "rings") {
        app.insert_resource(crate::plugins::ULTRA_RASTER_BUDGET);
    }
    app.insert_resource(prefs);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 60.,
    )));
    ViewerPlugin::install_offscreen(&mut app, size, default());
    if profile() == "rings" {
        // Test-only cost control. Omit just the cross-actor exterior search
        // before the camera loads its shader. This loses foreground ink.
        let path = std::path::Path::new("bevy_animated_pointclouds/shaders/raster/contours.wesl");
        let shader = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl"
        ));
        let search = "@if(VIEW_BATCH) line = foreground_ink(centre, wall, line, lane);";
        assert_eq!(shader.matches(search).count(), 1);
        app.world()
            .resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>()
            .insert_asset(
                path.to_owned(),
                path,
                shader.replace(search, "").into_bytes(),
            );
    }
    assert!(env::var_os("RWR_GPU_GUARD").is_some());
    gpu_benchmark::install(&mut app, false);
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    if env::var_os("RWR_ADAPTIVE_TILES").is_some() {
        assert_eq!(profile(), "ultra");
        #[cfg(feature = "visibility-probe")]
        bevy_voxel_anim::diagnostics::enable_adaptive_tile_trial(app.sub_app_mut(RenderApp));
        #[cfg(not(feature = "visibility-probe"))]
        panic!("adaptive tests require visibility-probe");
    }
    gpu_benchmark::supervision::admit(&mut app, "viewer").unwrap();
    let startup = Instant::now();
    app.update();
    if timed {
        gpu_benchmark::supervision::admit_timing(&mut app, "viewer-captures").unwrap();
        gpu_benchmark::supervision::boundary(&mut app, "before").unwrap();
    }
    let start = Instant::now();
    let mut longest = start.duration_since(startup);
    loop {
        let clock = Instant::now();
        app.update();
        longest = longest.max(clock.elapsed());
        let world = app.world_mut();
        assert!(start.elapsed().as_secs() < 60);
        if external && world.contains_resource::<ViewerStartup>() {
            continue;
        }
        let Ok(mut player) = world.query::<&mut AnimationPlayer>().single_mut(world) else {
            continue;
        };
        player.playing = false;
        if external {
            assert_eq!(player.clip_name, "running");
        }
        let camera = world
            .query_filtered::<Entity, With<ViewerCamera>>()
            .single(world)
            .unwrap();
        if profile() == "classic" {
            world
                .entity_mut(camera)
                .remove::<bevy_voxel_anim::VoxelStandardCamera>();
        }
        eprintln!(
            "adapter {:?}",
            world.resource::<RenderAdapterInfo>().backend
        );
        if external && !timed {
            // Include pipeline work through the first native single-view frame.
            // Keep the GPU supervisor handshake and the grid transition outside.
            while !report(&app, camera).is_some_and(|r| r.complete && r.expected == 1) {
                assert!(startup.elapsed() < Duration::from_secs(60));
                let clock = Instant::now();
                app.update();
                longest = longest.max(clock.elapsed());
            }
            eprintln!(
                "startup,{:.4},{:.4}",
                startup.elapsed().as_secs_f64() * 1000.,
                longest.as_secs_f64() * 1000.
            );
        }
        return (app, camera);
    }
}

fn profile() -> String {
    env::var("RWR_VIEW_PROFILE").unwrap_or_else(|_| "ultra".into())
}
#[derive(Clone, Copy, Debug)]
struct Observation {
    generation: u64,
    frame: u64,
    expected: usize,
    complete: bool,
}
fn report(app: &App, camera: Entity) -> Option<Observation> {
    if !matches!(profile().as_str(), "ultra" | "rings") {
        let status = app.world().resource::<VoxelRenderStatus>();
        let r = status.view(camera)?;
        assert!(status.raster(camera).is_none());
        return Some(Observation {
            generation: r.generation,
            frame: r.frame,
            expected: r.expected,
            complete: status.standard(camera) == (profile() == "high")
                && r.submitted() == r.expected
                && r.expected > 0
                && r.vertex == 0
                && if matches!(profile().as_str(), "medium" | "main") {
                    r.compute as usize == r.expected
                } else {
                    r.compacted == r.indirect
                        && (r.compute == 0
                            || app
                                .world()
                                .get::<bevy_voxel_anim::VoxelCameraFade>(camera)
                                .is_some())
                },
        });
    }
    app.world()
        .resource::<VoxelRenderStatus>()
        .raster(camera)
        .map(|r| Observation {
            generation: r.generation,
            frame: r.frame,
            expected: r.expected,
            complete: r.matches_request(),
        })
}

fn settle(app: &mut App, camera: Entity, expected: std::ops::RangeInclusive<usize>) -> Observation {
    // Publication trails main-world changes. A replaced model can report
    // the previous count for one frame before its uploads go pending.
    let mut previous = None;
    let mut last: Option<Observation> = None;
    let mut consecutive = 0;
    for _ in 0..300 {
        app.update();
        let Some(r) = report(app, camera) else {
            last = None;
            continue;
        };
        if r.complete && expected.contains(&r.expected) {
            consecutive = if last.is_some_and(|prior| {
                r.expected == prior.expected
                    && r.generation == prior.generation
                    && r.frame > prior.frame
            }) {
                consecutive + 1
            } else {
                1
            };
            if consecutive >= 4 {
                return r;
            }
            last = Some(r);
            continue;
        }
        last = None;
        if previous != Some((r.complete, r.expected)) {
            eprintln!("waiting {r:?}");
            previous = Some((r.complete, r.expected));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no complete view: {:?}", report(app, camera));
}

fn frame(app: &mut App, camera: Entity, name: &str, expected: usize) -> Vec<u8> {
    frame_at(app, camera, name, expected, SIZE)
}

fn frame_at(app: &mut App, camera: Entity, name: &str, expected: usize, size: UVec2) -> Vec<u8> {
    let mut r = settle(app, camera, expected..=expected);
    let mut peak = allocated(app);
    for i in 0..180 {
        if i == 40 {
            let shot = camera_shot_at(app.world_mut(), size);
            app.world_mut().spawn(shot).observe(
                |event: On<ScreenshotCaptured>, mut commands: Commands| {
                    commands.insert_resource(Pixels(event.image.data.clone().unwrap()));
                },
            );
        }
        app.update();
        let next = report(app, camera).unwrap();
        assert!(
            next.complete
                && next.expected == expected
                && next.generation == r.generation
                && next.frame > r.frame,
            "{name}: {next:?}"
        );
        r = next;
        peak = peak.max(allocated(app));
        if let Some(Pixels(bytes)) = app.world_mut().remove_resource::<Pixels>() {
            eprintln!("frame {name} peak_bytes={peak} {r:?}");
            let dir = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("{name}.rgba"));
            assert!(!path.exists());
            std::fs::write(path, &bytes).unwrap();
            let (pixels, tail) = bytes.as_chunks::<4>();
            assert!(tail.is_empty() && pixels.len() == size.element_product() as usize);
            assert!(pixels.iter().filter(|p| **p != pixels[0]).count() > 500);
            return bytes;
        }
    }
    panic!("missing screenshot");
}

#[test]
#[ignore = "supervised embedded viewer"]
fn raster_embedded() {
    let (mut app, cam) = host(false);
    let hud = frame(&mut app, cam, "embedded-hud", 1);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    let clean = frame(&mut app, cam, "embedded", 1);
    assert!(hud != clean);
    app.world_mut()
        .resource_mut::<AnimationViewer>()
        .show_sticks = true;
    assert!(clean != frame(&mut app, cam, "sticks", 1));
    app.world_mut()
        .resource_mut::<AnimationViewer>()
        .show_sticks = false;
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = true;
    assert!(clean != frame(&mut app, cam, "palette", 1));
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bone_colors = false;
    assert!(clean == frame(&mut app, cam, "restored", 1));
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

// A real opaque wall and transparent pane pass through Bevy's 3D phases.
fn panel(app: &mut App, camera: Entity, blend: bool) -> Entity {
    let world = app.world_mut();
    let view = *world.get::<Transform>(camera).unwrap();
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(5., 28.));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: if blend {
                Color::linear_rgba(1., 0., 0., 0.5)
            } else {
                Color::srgb(0., 1., 0.)
            },
            unlit: true,
            alpha_mode: if blend {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        });
    world
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            view * Transform::from_xyz(0., 0., -20.),
        ))
        .id()
}

#[test]
#[ignore = "supervised installed viewer and live LAB BENCH"]
fn raster_catalogue() {
    let (mut app, cam) = host(true);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    let clean = frame(&mut app, cam, "cowboy", 1);
    let wall = panel(&mut app, cam, false);
    let blocked = frame(&mut app, cam, "wall", 1);
    let centre = (300 * 800 + 400) * 4;
    assert!(blocked[centre + 1] > 230 && clean != blocked);
    app.world_mut().despawn(wall);
    let pane = panel(&mut app, cam, true);
    let front = frame(&mut app, cam, "pane", 1);
    assert!(front != blocked && front != clean);
    app.world_mut().despawn(pane);
    assert!(clean == frame(&mut app, cam, "clear", 1));
    app.world_mut()
        .run_system_once(|mut commands: Commands, mut data: CatalogSelection| {
            let index = data
                .catalog
                .models
                .iter()
                .position(|(name, _)| name == "costume_panda")
                .unwrap();
            activate_external_model(
                &mut commands,
                &data.catalog,
                &mut data.selection,
                &data.animations,
                index,
                Some("salute"),
            );
        })
        .unwrap();
    assert!(clean != frame(&mut app, cam, "panda", 1));
    grid(&mut app, cam);
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

fn grid(app: &mut App, cam: Entity) {
    let total = app.world().resource::<LoadedCatalog>().models.len();
    assert!(total > 3);
    app.world_mut().write_message(ToggleGrid);
    for _ in 0..20 {
        app.update();
    }
    let world = app.world_mut();
    let mut actors: Vec<_> = world
        .query::<(Entity, &VoxelModelRef, &Transform)>()
        .iter(world)
        .map(|(id, m, t)| (id, m.0.clone(), *t))
        .collect();
    assert_eq!(actors.len(), total);
    // The first catalogue members can all be variants of one costume.
    // Exercise both single- and multi-chunk models on the same rig.
    let models = [
        "soldier_cowboy_pink",
        "costume_panda",
        "soldier_agent_female",
    ]
    .map(|stem| {
        world
            .resource::<LoadedCatalog>()
            .models
            .iter()
            .find(|(name, _)| name == stem)
            .unwrap()
            .1
            .id()
    });
    actors.sort_unstable_by_key(|(_, handle, _)| {
        models.iter().position(|&m| m == handle.id()).unwrap_or(3)
    });
    for (actor, model) in actors.iter().zip(models) {
        assert_eq!(actor.1.id(), model);
    }
    let focus = Vec3::new(0., 27.5, 0.);
    let original = *world.get::<Transform>(cam).unwrap();
    world
        .entity_mut(cam)
        .insert(Transform::from_translation(focus + Vec3::Z * 160.).looking_at(focus, Vec3::Y));
    for (i, (id, _, _)) in actors.iter().enumerate() {
        let mut root = world.entity_mut(*id);
        let mut player = root.get_mut::<AnimationPlayer>().unwrap();
        player.clip_name = "running".into();
        player.playing = false;
        player.time = 0.2;
        if i < 3 {
            player.time = [0., 0.15, 0.3][i];
            root.insert(Transform::from_xyz([-40., 0., 40.][i], 0., 0.));
        } else {
            root.insert(Visibility::Hidden);
        }
    }
    let before = frame(app, cam, "mixed", 3);
    compare_solos(app, cam, [actors[0].0, actors[1].0, actors[2].0], &before);
    let change = |app: &mut App, t| {
        app.world_mut()
            .get_mut::<AnimationPlayer>(actors[1].0)
            .unwrap()
            .time = t;
    };
    change(app, 0.4);
    let after = frame(app, cam, "independent", 3);
    assert!(before != after);
    for (line_a, line_b) in before
        .as_chunks::<3200>()
        .0
        .iter()
        .zip(after.as_chunks::<3200>().0)
    {
        assert!(line_a[..800] == line_b[..800] && line_a[2400..] == line_b[2400..]);
    }
    change(app, 0.15);
    assert!(before == frame(app, cam, "mixed-restored", 3));
    for (id, _, transform) in actors {
        app.world_mut()
            .entity_mut(id)
            .insert((Visibility::Inherited, transform));
    }
    app.world_mut().entity_mut(cam).insert(original);
    let full = frame(app, cam, "full", total);
    let wall = panel(app, cam, false);
    let blocked = frame(app, cam, "full-wall", total);
    assert!(blocked != full && blocked[(300 * 800 + 400) * 4 + 1] > 230);
    app.world_mut().despawn(wall);
    app.world_mut().entity_mut(cam).insert(
        Transform::from_translation(focus + (original.translation - focus) * 0.3)
            .looking_at(focus, Vec3::Y),
    );
    let partial = settle(app, cam, 2..=total - 1).expected;
    assert!(full != frame(app, cam, "partial", partial));
    app.world_mut().entity_mut(cam).insert(original);
    assert!(full == frame(app, cam, "full-restored", total));
}

// The three silhouettes are disjoint. Their union must reconstruct the
// complete mixed frame exactly, including antialiased contour samples.
fn compare_solos(app: &mut App, cam: Entity, actors: [Entity; 3], batch: &[u8]) {
    let mut union = batch[..4].repeat(batch.len() / 4);
    for (name, actor) in ["cowboy-solo", "panda-solo", "agent-solo"]
        .into_iter()
        .zip(actors)
    {
        for id in actors {
            app.world_mut().entity_mut(id).insert(if actor == id {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        let solo = frame(app, cam, name, 1);
        for (target, pixel) in union
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(solo.as_chunks::<4>().0)
        {
            if pixel != &batch[..4] {
                assert_eq!(target, &batch[..4]);
                *target = *pixel;
            }
        }
    }
    for id in actors {
        app.world_mut().entity_mut(id).insert(Visibility::Inherited);
    }
    assert!(batch == union);
}

// Isolate the foreground ink from the rear body and its own black outline.
// The models are separated in depth, even with both limbs fully extended.
#[test]
#[ignore = "supervised Standard contour overlap with installed vanilla models"]
fn raster_overlap() {
    fn pixels(bytes: &[u8]) -> &[[u8; 4]] {
        bytes.as_chunks::<4>().0
    }

    let (mut app, cam, front, back) = pair();
    let world = app.world_mut();
    world.entity_mut(back).insert(Visibility::Inherited);
    let rear = frame(&mut app, cam, "rear-only", 1);
    app.world_mut().entity_mut(back).insert(Visibility::Hidden);
    app.world_mut()
        .entity_mut(front)
        .insert(Visibility::Inherited);
    let solo = frame(&mut app, cam, "front-only", 1);
    app.world_mut()
        .entity_mut(back)
        .insert(Visibility::Inherited);
    let both = frame(&mut app, cam, "overlap", 2);
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();

    // Exclude mixed MSAA pixels. Fully covered foreground ink must
    // survive a change of background, including its outermost ring.
    let mut tested = 0;
    let mut missing = 0;
    for ((a, b), c) in pixels(&solo).iter().zip(pixels(&rear)).zip(pixels(&both)) {
        if a == &[0, 255, 0, 255] && b != &rear[..4] {
            tested += 1;
            missing += usize::from(a != c);
        }
    }
    eprintln!("foreground ink over rear actor: {missing} of {tested} pixels changed");
    assert!(tested > 500);
    assert_eq!(missing, 0);
}

fn pair() -> (App, Entity, Entity, Entity) {
    pair_with("soldier_cowboy_pink")
}

fn pair_with(subject: &str) -> (App, Entity, Entity, Entity) {
    arrange_pair(subject, host(true))
}

fn arrange_pair(subject: &str, (mut app, cam): (App, Entity)) -> (App, Entity, Entity, Entity) {
    use bevy_voxel_anim::SkinnedUniforms;
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    app.world_mut().write_message(ToggleGrid);
    for _ in 0..20 {
        app.update();
    }
    let world = app.world_mut();
    let [foreground, panda] = [subject, "costume_panda"].map(|name| {
        world
            .resource::<LoadedCatalog>()
            .models
            .iter()
            .find(|(n, _)| n == name)
            .unwrap()
            .1
            .id()
    });
    let mut pair = [Entity::PLACEHOLDER; 2];
    for (entity, model, mut visibility, mut transform) in world
        .query::<(Entity, &VoxelModelRef, &mut Visibility, &mut Transform)>()
        .iter_mut(world)
    {
        *visibility = Visibility::Hidden;
        if model.0.id() == foreground {
            pair[0] = entity;
            *transform = Transform::IDENTITY;
        } else if model.0.id() == panda {
            pair[1] = entity;
            *transform = Transform::from_xyz(3., -27.5, -65.).with_scale(Vec3::splat(2.));
        }
    }
    let [front, back] = pair;
    world
        .entity_mut(cam)
        .insert(Transform::from_xyz(0., 27.5, 67.));
    for (parent, mut style) in world
        .query::<(&ChildOf, &mut SkinnedUniforms)>()
        .iter_mut(world)
    {
        if parent.parent() == front {
            style.outline_color = Vec4::new(0., 1., 0., 1.);
        }
    }
    (app, cam, front, back)
}

#[test]
#[ignore = "supervised High visibility on the vanilla pair"]
fn raster_visibility_previews() {
    use bevy_voxel_anim::{
        VoxelCameraFade, VoxelOutlineSettings,
        diagnostics::{VisibilityDiagnostics, VisibilityMode},
    };

    assert_eq!(profile(), "high");
    let (mut app, cam, front, back) = pair();
    app.world_mut().entity_mut(cam).remove::<VoxelCameraFade>();
    for actor in [front, back] {
        app.world_mut()
            .entity_mut(actor)
            .insert(Visibility::Inherited);
    }
    // Keep the pose fixed. F7 must only change the preview, and a round trip
    // through the large-point bypass must restore the original composite.
    let original = frame(&mut app, cam, "original", 2);
    let mut preview = |mode, name| {
        app.world_mut().resource_mut::<VisibilityDiagnostics>().mode = mode;
        frame(&mut app, cam, name, 2)
    };
    assert!(original == preview(VisibilityMode::Counts, "counts"));
    let points = preview(VisibilityMode::Points, "points");
    let depth = preview(VisibilityMode::Depth, "depth");
    assert!(points != original && depth != original && points != depth);
    assert!(original == preview(VisibilityMode::Off, "off"));
    let mut ink = |enabled, minimum_width, maximum_width, name| {
        app.insert_resource(VoxelOutlineSettings {
            enabled,
            minimum_width,
            maximum_width,
            ..default()
        });
        frame(&mut app, cam, name, 2)
    };
    let bare = ink(false, 1., 4., "bare");
    let thin = ink(true, 1., 2., "thin");
    let thick = ink(true, 2., 4., "thick");
    assert!(bare != thin && thin != thick);
    app.insert_resource(VoxelOutlineSettings::default());
    let mut route = vec![original];
    for (index, distance) in [45., 30., 20., 30., 45., 67.].into_iter().enumerate() {
        app.world_mut()
            .entity_mut(cam)
            .insert(Transform::from_xyz(0., 27.5, distance));
        let image = frame(&mut app, cam, &format!("route-{index}"), 2);
        if index < 2 {
            route.push(image);
        } else if index > 2 {
            assert!(route.pop().unwrap() == image, "return at {distance}");
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised High visibility on the vanilla pair"]
fn raster_fade_visibility() {
    use bevy_voxel_anim::{
        VoxelCount,
        diagnostics::{VisibilityDiagnostics, VisibilityMode, VisibilityReading},
    };

    assert_eq!(profile(), "high");
    let (mut app, cam, front, back) = pair();
    let world = app.world_mut();
    world.resource_mut::<VisibilityDiagnostics>().mode = VisibilityMode::Counts;
    world
        .entity_mut(cam)
        .insert(bevy_voxel_anim::VoxelCameraFade);
    world.entity_mut(front).insert(Visibility::Inherited);
    let rear_points = world.get::<VoxelCount>(back).unwrap().0;
    let both = rear_points + world.get::<VoxelCount>(front).unwrap().0;
    // A cold start can still be drawing the temporary vertex fallback after
    // twelve updates. Establish High before testing the F7 transitions.
    world.entity_mut(back).insert(Visibility::Inherited);
    settle(&mut app, cam, 2..=2);
    for (distance, rear, opaque) in [
        (35., true, both),
        (22.5, true, rear_points),
        (22.5, false, 0),
        (10., false, 0),
        (35., true, both),
    ] {
        app.world_mut().entity_mut(back).insert(if rear {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        app.world_mut()
            .entity_mut(cam)
            .insert(Transform::from_xyz(0., 27.5, distance));
        // Publication trails the camera change. Allow the asynchronous
        // counter to deliver its first readback for the new route.
        for _ in 0..12 {
            app.update();
        }
        let start = Instant::now();
        while app.world().resource::<VisibilityDiagnostics>().reading == VisibilityReading::Pending
        {
            assert!(start.elapsed() < Duration::from_secs(3));
            app.update();
        }
        let r = app
            .world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .unwrap();
        let reading = app.world().resource::<VisibilityDiagnostics>().reading;
        eprintln!("F7 {distance} rear={rear} {r:?} {reading:?}");
        assert_eq!(r.issue, None);
        assert_eq!(r.compacted, r.indirect);
        assert_eq!(r.has_indirect_fade(), distance > 15. && distance < 30.);
        match reading {
            VisibilityReading::Sample {
                submitted,
                retained,
            } => {
                assert_eq!(submitted as usize, opaque);
                assert!(retained > 0 && retained <= submitted);
            }
            VisibilityReading::Bypassed => assert!(opaque == 0 && r.has_indirect_fade()),
            VisibilityReading::Empty => assert!(opaque == 0 && r.expected == 0),
            _ => panic!("unexpected F7 reading {reading:?}"),
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised High and Ultra selection across interactive viewer modes"]
fn selection_glow_follows_the_grid() {
    use crate::plugins::viewer::{catalog::ViewerSelection, settings::SelectionGlow};
    use bevy_voxel_anim::VoxelSelectionGlow;
    let (mut app, cam) = host(true);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    let selected = |app: &mut App| {
        let world = app.world_mut();
        let (entity, model, glow) = world
            .query::<(Entity, &VoxelModelRef, &VoxelSelectionGlow)>()
            .single(world)
            .unwrap();
        let index = world.resource::<ViewerSelection>().active;
        assert_eq!(
            model.0.id(),
            world.resource::<LoadedCatalog>().models[index].1.id()
        );
        (entity, glow.radius)
    };
    app.insert_resource(SelectionGlow::Cyan);
    let _ = frame(&mut app, cam, "single", 1);
    let (original, radius) = selected(&mut app);
    assert!(
        (radius - 16.).abs() < f32::EPSILON,
        "single radius {radius}"
    );
    app.world_mut().write_message(ToggleGrid);
    let count = app.world().resource::<LoadedCatalog>().models.len();
    for _ in 0..20 {
        app.update();
    }
    // Match the range reference independently of grid spawn timing.
    let world = app.world_mut();
    for mut player in world.query::<&mut AnimationPlayer>().iter_mut(world) {
        player.playing = false;
        player.clip_name = "running".into();
        player.time = 0.2;
    }
    for (name, clear) in [
        ("dark", Color::srgb_u8(33, 35, 44)),
        ("light", Color::srgb_u8(239, 235, 222)),
    ] {
        app.world_mut().resource_mut::<ClearColor>().0 = clear;
        app.insert_resource(SelectionGlow::Cyan);
        let cyan = frame(&mut app, cam, &format!("{name}-cyan"), count);
        let (grid, radius) = selected(&mut app);
        assert_ne!(grid, original);
        assert!((radius - 4.).abs() < f32::EPSILON, "grid radius {radius}");
        app.insert_resource(SelectionGlow::Dark);
        let dark = frame(&mut app, cam, &format!("{name}-contrast"), count);
        app.insert_resource(SelectionGlow::Off);
        let plain = frame(&mut app, cam, &format!("{name}-off"), count);
        assert!(cyan != plain && dark != plain && cyan != dark);
        assert!(app.world().get::<VoxelSelectionGlow>(grid).is_none());
    }
    app.insert_resource(SelectionGlow::Dark);
    app.world_mut().write_message(ToggleGrid);
    let _ = frame(&mut app, cam, "returned", 1);
    let (returned, _) = selected(&mut app);
    assert_ne!(returned, original);
    // A host override survives both a preview change and switching off.
    app.world_mut()
        .get_mut::<VoxelSelectionGlow>(returned)
        .unwrap()
        .radius = 9.;
    app.insert_resource(SelectionGlow::Cyan);
    app.update();
    app.insert_resource(SelectionGlow::Off);
    app.update();
    assert!((selected(&mut app).1 - 9.).abs() < f32::EPSILON);
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised High and Ultra selection through camera fade"]
fn raster_selection_fade() {
    use bevy_voxel_anim::{VoxelCameraFade, VoxelCameraFadeRange, VoxelSelectionGlow};
    let (mut app, cam, front, back) = pair();
    let world = app.world_mut();
    // Vary only the fade range so the same pixels show the effect at each step.
    world.entity_mut(cam).insert((
        Transform::from_xyz(0., 27.5, 102.),
        VoxelCameraFade,
        VoxelCameraFadeRange::new(94., 109.).unwrap(),
    ));
    for (actor, x, z) in [(front, -9., 0.), (back, 9., -50.)] {
        world
            .entity_mut(actor)
            .insert((Visibility::Inherited, Transform::from_xyz(x, 0., z)));
        let mut player = world.get_mut::<AnimationPlayer>(actor).unwrap();
        player.playing = false;
        player.clip_name = "running".into();
        player.time = 0.2;
    }
    let plain = frame(&mut app, cam, "plain", 2);
    let status = app.world().resource::<VoxelRenderStatus>();
    if let Some(r) = status.raster(cam) {
        assert_eq!(r.partial, 1);
    } else {
        assert_eq!(status.view(cam).unwrap().compute, 1);
    }
    app.world_mut()
        .entity_mut(back)
        .insert(VoxelSelectionGlow::default());
    // The single-owner and paired pipelines compile lazily.
    let changed = |app: &mut App, label: &str, previous: &[u8]| {
        (0..12)
            .map(|i| frame(app, cam, &format!("{label}-{i}"), 2))
            .find(|pixels| pixels != previous)
            .unwrap_or_else(|| panic!("missing glow on {label}"))
    };
    let rear = changed(&mut app, "rear", &plain);
    app.world_mut()
        .entity_mut(front)
        .insert(VoxelSelectionGlow {
            colour: LinearRgba::new(1., 0., 0., 0.75),
            ..default()
        });
    let both = changed(&mut app, "both", &rear);
    app.world_mut().entity_mut(back).insert(Visibility::Hidden);
    let solo = frame(&mut app, cam, "solo", 1);
    app.world_mut()
        .entity_mut(back)
        .insert(Visibility::Inherited);
    assert!(frame(&mut app, cam, "restored", 2) == both);
    app.world_mut()
        .entity_mut(front)
        .remove::<VoxelSelectionGlow>();
    assert!(frame(&mut app, cam, "rear-again", 2) == rear);
    app.world_mut().entity_mut(back).insert(Visibility::Hidden);
    assert!(frame(&mut app, cam, "solo-plain", 1) != solo);
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised camera-proximity comparison on the vanilla pair"]
fn raster_fade() {
    let (mut app, cam, front, back) = pair();
    let world = app.world_mut();
    let handle = &world.get::<VoxelModelRef>(front).unwrap().0;
    let model = world
        .resource::<Assets<bevy_rwr_assets::VoxelModelAsset>>()
        .get(handle)
        .unwrap();
    let (lo, hi) = model
        .rest_particle_positions
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    let centre = lo.midpoint(hi);
    world
        .entity_mut(cam)
        .insert(bevy_voxel_anim::VoxelCameraFade);
    world.entity_mut(back).insert(Visibility::Inherited);
    world.entity_mut(front).insert(Visibility::Inherited);
    for (name, dist) in [
        ("opaque", 30.),
        ("mid", 22.5),
        ("hidden", 15.),
        ("return", 30.),
    ] {
        app.world_mut()
            .entity_mut(cam)
            .insert(Transform::from_translation(centre + Vec3::Z * dist));
        for _ in 0..8 {
            app.update();
        }
        let visible = if name == "hidden" { 1 } else { 2 };
        let shot = frame(&mut app, cam, name, visible);
        let status = app.world().resource::<VoxelRenderStatus>();
        if let Some(r) = status.raster(cam) {
            assert_eq!(r.partial, usize::from(name == "mid"));
            assert_eq!(r.hidden, usize::from(name == "hidden"));
        } else if profile() == "high" {
            assert_eq!(status.view(cam).unwrap().compute, u32::from(name == "mid"));
        }
        if dist < 30. {
            app.world_mut().entity_mut(front).insert(Visibility::Hidden);
            let rear = frame(&mut app, cam, &format!("{name}-rear"), 1);
            assert_eq!(shot == rear, name == "hidden");
            app.world_mut()
                .entity_mut(front)
                .insert(Visibility::Inherited);
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised profile admission and view recovery"]
fn raster_recovery() {
    let (mut app, cam) = start_view(false, false);
    settle(&mut app, cam, 1..=1);
    resize(&mut app, cam, UVec2::new(641, 479));
    settle(&mut app, cam, 1..=1);
    if profile() == "ultra" {
        app.world_mut().insert_resource(VoxelRasterBudget(0));
        for _ in 0..18 {
            app.update();
        }
        let status = app.world().resource::<VoxelRenderStatus>();
        let result = status.raster(cam).unwrap();
        assert_eq!(
            result.issue,
            Some(bevy_voxel_anim::VoxelRasterIssue::Budget)
        );
        assert_eq!((result.composed, result.billboards), (0, 1));
        app.world_mut()
            .insert_resource(crate::plugins::ULTRA_RASTER_BUDGET);
    }
    resize(&mut app, cam, SIZE);
    gpu_benchmark::supervision::admit_timing(&mut app, "post-resize").unwrap();
    gpu_benchmark::supervision::boundary(&mut app, "before").unwrap();
    settle(&mut app, cam, 1..=1);
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

// Run separately after reviewing captures. No screenshot, timestamp or UI
// work in the timed intervals. These are host intervals, not display FPS.
#[test]
#[ignore = "supervised matched profile timing"]
fn raster_intervals() {
    let (mut app, cam) = start_sized(true, true, HD);
    #[cfg(feature = "visibility-probe")]
    if profile() == "main" {
        let view = app.world().get::<RenderEntity>(cam).unwrap().id();
        app.sub_app_mut(RenderApp)
            .world_mut()
            .entity_mut(view)
            .insert(bevy_voxel_anim::diagnostics::MainOnlyBillboards);
    }
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    let total = app.world().resource::<LoadedCatalog>().models.len();
    for scene in ["single", "full", "partial"] {
        if scene == "single" {
            app.world_mut()
                .entity_mut(cam)
                .insert(Transform::from_xyz(0., 27.5, 90.));
        }
        if scene == "full" {
            app.world_mut().write_message(ToggleGrid);
        }
        if scene == "partial" {
            let mut t = app.world_mut().get_mut::<Transform>(cam).unwrap();
            let focus = Vec3::new(0., 27.5, 0.);
            t.translation = focus + (t.translation - focus) * 0.3;
            t.look_at(focus, Vec3::Y);
        }
        for _ in 0..24 {
            app.update();
        }
        let expected = match scene {
            "single" => 1..=1,
            "full" => total..=total,
            _ => 2..=total - 1,
        };
        settle(&mut app, cam, expected.clone());
        for playing in [true, false] {
            let world = app.world_mut();
            for mut player in world.query::<&mut AnimationPlayer>().iter_mut(world) {
                player.playing = playing;
            }
            intervals(&mut app, cam, scene, playing, &expected);
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

#[test]
#[ignore = "supervised fixed-camera opaque and near-fade controls"]
fn raster_pair_intervals() {
    let (mut app, cam, front, back) = pair();
    let world = app.world_mut();
    for actor in [front, back] {
        world.entity_mut(actor).insert(Visibility::Inherited);
        world.get_mut::<AnimationPlayer>(actor).unwrap().playing = false;
    }
    world
        .entity_mut(cam)
        .insert(Transform::from_xyz(0., 27.5, 22.5))
        .remove::<bevy_voxel_anim::VoxelCameraFade>();
    for scene in ["opaque", "fade"] {
        if scene == "fade" {
            app.world_mut()
                .entity_mut(cam)
                .insert(bevy_voxel_anim::VoxelCameraFade);
        }
        settle(&mut app, cam, 2..=2);
        intervals(&mut app, cam, scene, false, &(2..=2));
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

fn intervals(
    app: &mut App,
    cam: Entity,
    scene: &str,
    playing: bool,
    expected: &std::ops::RangeInclusive<usize>,
) {
    // Animation changes membership along a partial frustum. Check every
    // report against the workload range rather than freezing one count.
    for _ in 0..16 {
        app.update();
    }
    let mut prior = report(app, cam).unwrap();
    let mut samples = Vec::with_capacity(120);
    #[cfg(feature = "visibility-probe")]
    let adaptive = env::var_os("RWR_ADAPTIVE_TILES").is_some();
    let mut peak = 0;
    for _ in 0..120 {
        let start = Instant::now();
        app.update();
        samples.push(start.elapsed().as_secs_f64() * 1000.);
        #[cfg(feature = "visibility-probe")]
        if adaptive {
            let view = app.world().get::<RenderEntity>(cam).unwrap().id();
            assert!(bevy_voxel_anim::diagnostics::adaptive_tiles_fit(
                app.sub_app(RenderApp).world(),
                view
            ));
        }
        let next = report(app, cam).unwrap();
        assert!(
            next.complete
                && expected.contains(&next.expected)
                && next.frame == prior.frame + 1
                && next.generation == prior.generation,
            "{next:?}"
        );
        if matches!(scene, "opaque" | "fade") {
            let status = app.world().resource::<VoxelRenderStatus>();
            if let Some(r) = status.raster(cam) {
                assert_eq!(r.partial, usize::from(scene == "fade"));
                assert_eq!(r.hidden, 0);
            } else if profile() == "high" {
                assert_eq!(
                    status.view(cam).unwrap().compute,
                    u32::from(scene == "fade")
                );
            }
        }
        prior = next;
        peak = peak.max(allocated(app));
    }
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "over-budget,{scene},{playing},{}",
        samples.iter().filter(|&&ms| ms > 16.67).count()
    );
    eprintln!(
        "profile,{},{scene},{playing},{},{:.5},{:.5},{peak}",
        profile(),
        prior.expected,
        samples[59].midpoint(samples[60]),
        samples[113]
    );
}

#[test]
#[ignore = "supervised uninked winners and second camera isolation"]
fn raster_inspect() {
    use bevy_voxel_anim::{BillboardCapture, SkinnedUniforms};
    let (mut app, cam, front, back) = pair();
    let world = app.world_mut();
    world.entity_mut(front).insert(Visibility::Inherited);
    world.entity_mut(back).insert(Visibility::Inherited);
    let billboard = world
        .query::<(Entity, &ChildOf, &SkinnedUniforms)>()
        .iter(world)
        .find(|(_, parent, _)| parent.parent() == front)
        .unwrap()
        .0;
    let original = frame(&mut app, cam, "outlined", 2);
    let world = app.world_mut();
    let image = Image::new_target_texture(320, 240, TextureFormat::Rgba8UnormSrgb, None);
    let handle = world.resource_mut::<Assets<Image>>().add(image);
    let transform = *world.get::<Transform>(cam).unwrap();
    let other = world
        .spawn((
            Camera3d::default(),
            Camera {
                order: 9,
                ..default()
            },
            transform,
            RenderTarget::Image(handle.into()),
            bevy::render::view::NoIndirectDrawing,
            BillboardCapture::new(billboard),
        ))
        .id();
    settle(&mut app, cam, 2..=2);
    for _ in 0..50 {
        app.update();
        assert!(report(&app, cam).is_some_and(|r| r.complete));
    }
    let status = app.world().resource::<VoxelRenderStatus>();
    assert!(!status.standard(other) && status.raster(other).is_none());
    let snapshot = status.view(other).unwrap();
    assert_eq!(snapshot.compute + snapshot.vertex, 2);
    assert_eq!(snapshot.compacted, 0);
    app.world_mut().despawn(other);
    assert!(original == frame(&mut app, cam, "restored-capture", 2));
    let world = app.world_mut();
    for mut style in world.query::<&mut SkinnedUniforms>().iter_mut(world) {
        style.outline_color = Vec4::ZERO;
    }
    let body = frame(&mut app, cam, "body", 2);
    assert!(original != body);
    // Compare uninked coverage and depth competition at the same sampled poses.
    for (i, time) in [0., 0.15, 0.3].into_iter().enumerate() {
        let world = app.world_mut();
        for mut player in world.query::<&mut AnimationPlayer>().iter_mut(world) {
            player.playing = false;
            player.clip_name = "running".into();
            player.time = time;
        }
        let raw = frame(&mut app, cam, &format!("body-{i}"), 2);
        let world = app.world_mut();
        for (parent, mut style) in world
            .query::<(&ChildOf, &mut SkinnedUniforms)>()
            .iter_mut(world)
        {
            style.outline_color = if parent.parent() == front {
                Vec4::new(0., 1., 0., 1.)
            } else {
                Vec4::W
            };
        }
        let ink = frame(&mut app, cam, &format!("ink-{i}"), 2);
        assert!(raw != ink);
        let world = app.world_mut();
        for mut style in world.query::<&mut SkinnedUniforms>().iter_mut(world) {
            style.outline_color = Vec4::ZERO;
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}
