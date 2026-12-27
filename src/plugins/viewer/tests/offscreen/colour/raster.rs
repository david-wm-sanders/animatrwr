//! Plan 25, 9.6B.3F. Drive the actual viewer offscreen and accept only
//! fresh Standard composites throughout each readback, including the grid.
use super::*;
use crate::plugins::viewer::catalog::{CatalogSelection, activate_external_model};
use bevy::ecs::system::RunSystemOnce;
use bevy_voxel_anim::{VoxelRasterBudget, VoxelRasterReport, components::VoxelModelRef};
use rwr_catalog::integration::LoadedCatalog;

fn host(external: bool) -> (App, Entity) {
    let mut app = App::new();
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
    app.insert_resource(VoxelRenderPreferences::new(
        VoxelPath::ComputeDirect,
        default(),
    ))
    .insert_resource(VoxelRasterBudget(2 << 30))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 60.,
    )));
    ViewerPlugin::install_offscreen(&mut app, SIZE, default());
    assert!(env::var_os("RWR_GPU_GUARD").is_some());
    gpu_benchmark::install(&mut app, false);
    while app.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    gpu_benchmark::supervision::admit(&mut app, "viewer").unwrap();
    app.update();
    gpu_benchmark::supervision::admit_timing(&mut app, "viewer-captures").unwrap();
    gpu_benchmark::supervision::boundary(&mut app, "before").unwrap();
    let start = Instant::now();
    loop {
        app.update();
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
        eprintln!(
            "adapter {:?}",
            world.resource::<RenderAdapterInfo>().backend
        );
        return (app, camera);
    }
}

fn report(app: &App, camera: Entity) -> Option<VoxelRasterReport> {
    app.world()
        .resource::<VoxelRenderStatus>()
        .raster(camera)
        .copied()
}

fn settle(
    app: &mut App,
    camera: Entity,
    expected: std::ops::RangeInclusive<usize>,
) -> VoxelRasterReport {
    // Publication trails main-world changes. A replaced model can report
    // the previous count for one frame before its uploads go pending.
    let mut previous = None;
    let mut last: Option<VoxelRasterReport> = None;
    let mut consecutive = 0;
    for _ in 0..300 {
        app.update();
        let Some(r) = report(app, camera) else {
            last = None;
            continue;
        };
        if r.matches_request() && expected.contains(&r.expected) {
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
        if previous != Some((r.issue, r.expected)) {
            eprintln!("waiting {r:?}");
            previous = Some((r.issue, r.expected));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no complete view: {:?}", report(app, camera));
}

fn frame(app: &mut App, camera: Entity, name: &str, expected: usize) -> Vec<u8> {
    let mut r = settle(app, camera, expected..=expected);
    let mut peak = allocated(app);
    for i in 0..180 {
        if i == 40 {
            let shot = camera_shot(app.world_mut());
            app.world_mut().spawn(shot).observe(
                |event: On<ScreenshotCaptured>, mut commands: Commands| {
                    commands.insert_resource(Pixels(event.image.data.clone().unwrap()));
                },
            );
        }
        app.update();
        let next = report(app, camera).unwrap();
        assert!(
            next.matches_request()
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
            assert!(tail.is_empty() && pixels.len() == 800 * 600);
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
    use bevy_voxel_anim::SkinnedUniforms;

    fn pixels(bytes: &[u8]) -> &[[u8; 4]] {
        bytes.as_chunks::<4>().0
    }

    let (mut app, cam) = host(true);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    app.world_mut().write_message(ToggleGrid);
    for _ in 0..20 {
        app.update();
    }
    let world = app.world_mut();
    let [cowboy, panda] = ["soldier_cowboy_pink", "costume_panda"].map(|name| {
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
        if model.0.id() == cowboy {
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
