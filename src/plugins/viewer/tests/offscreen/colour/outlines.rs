//! Plan 33. A fixed camera and clip clock isolate outline coverage.
//! Run each capture, serial interval series and GPU profile in its own process.
mod workload;

use super::*;
use bevy_voxel_anim::{SkinnedUniforms, components::VoxelModelRef};
use rwr_catalog::integration::LoadedCatalog;

const TARGET: Vec3 = Vec3::new(0., 27.5, 0.);
const GRID: Vec3 = Vec3::new(0.65, 0.8, 0.65);

struct Scene {
    agent: Entity,
    panda: Entity,
    cowboy: Entity,
    roots: Vec<(Entity, Vec3)>,
}

impl Scene {
    fn grid(app: &mut App) -> Self {
        app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
        app.world_mut().write_message(ToggleGrid);
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &VoxelModelRef, &Transform)>();
        let mut find = |stem: &str| {
            let models = &world.resource::<LoadedCatalog>().models;
            let handle = &models.iter().find(|(n, _)| n == stem).unwrap().1;
            query
                .iter(world)
                .find(|(_, m, _)| m.0 == *handle)
                .unwrap()
                .0
        };
        let scene = Self {
            agent: find("soldier_agent_female"),
            panda: find("costume_panda"),
            cowboy: find("soldier_cowboy_pink"),
            roots: query
                .iter(world)
                .map(|(e, _, t)| (e, t.translation))
                .collect(),
        };
        assert_eq!(
            scene.roots.len(),
            world.resource::<LoadedCatalog>().models.len()
        );
        eprintln!("roster,{}", scene.roots.len());
        let mut appearances = world.query::<&SkinnedUniforms>();
        let u = appearances.iter(world).next().unwrap();
        eprintln!(
            "widths,{},{},bias,{}",
            u.point_size,
            u.point_size + 2. * u.outline_offset,
            u.outline_depth_offset
        );
        scene
    }

    fn set(
        &self,
        app: &mut App,
        camera: Entity,
        name: &str,
        time: f32,
        target: Vec3,
        offset: Vec3,
    ) {
        let world = app.world_mut();
        let pair = name.ends_with("-front");
        let single = match name {
            "cowboy" => self.cowboy,
            "panda" => self.panda,
            _ => self.agent,
        };
        for &(id, grid) in &self.roots {
            let mut root = world.entity_mut(id);
            let mut player = root.get_mut::<AnimationPlayer>().unwrap();
            assert_eq!(player.clip_name, "running");
            player.playing = false;
            player.time = time;
            let position = if matches!(name, "grid" | "full" | "partial") {
                Some(grid)
            } else if pair && (id == self.agent || id == self.panda) {
                let agent = id == self.agent;
                let near = agent == (name == "agent-front");
                Some(Vec3::new(
                    if agent { -6. } else { 6. },
                    0.,
                    if near { 14. } else { -14. },
                ))
            } else {
                (id == single).then_some(Vec3::ZERO)
            };
            if let Some(pos) = position {
                root.insert((Transform::from_translation(pos), Visibility::Inherited));
            } else {
                root.insert(Visibility::Hidden);
            }
        }
        let transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
        world.entity_mut(camera).insert(transform);
        for _ in 0..12 {
            app.update();
        }
        let world = app.world();
        let actual = world.get::<Transform>(camera).unwrap();
        assert!(actual.translation.abs_diff_eq(transform.translation, 1e-4));
        assert!(actual.rotation.dot(transform.rotation).abs() > 0.999_999);
        let report = world.resource::<VoxelRenderStatus>().view(camera).unwrap();
        assert!(
            report.matches_request() && report.compacted == 0,
            "{report:?}"
        );
        match name {
            "grid" | "partial" => assert!((2..self.roots.len()).contains(&report.expected)),
            "full" => assert_eq!(report.expected, self.roots.len()),
            _ => assert_eq!(report.expected, if pair { 2 } else { 1 }),
        }
        eprintln!(
            "pose,{name},{time},{target:?},{offset:?},visible,{}",
            report.expected
        );
    }

    fn references(&self, app: &mut App, camera: Entity) {
        for (name, offset) in [
            ("grid", Vec3::new(30., 9., 146.)),
            ("agent-front", Vec3::Z * 106.),
            ("panda-front", Vec3::Z * 106.),
            ("close", Vec3::Z * 82.),
            ("distant", Vec3::Z * 215.),
            ("oblique", Vec3::new(57., 30., 58.)),
            ("side", Vec3::new(84., 0., 7.)),
            ("crossed", Vec3::new(-72., 0., 40.)),
        ] {
            let target = if name == "grid" {
                Vec3::new(0., 25., 32.5)
            } else {
                Vec3::Y * 26.
            };
            self.set(app, camera, name, 0.1, target, offset);
            capture(app, camera, name);
        }
        for (name, offset) in [
            ("far", Vec3::Z * 215.),
            ("cowboy", Vec3::new(28., 9., 92.)),
            ("panda", Vec3::Z * 106.),
        ] {
            self.set(app, camera, name, 0.35, TARGET, offset);
            capture(app, camera, name);
        }
        for n in 0..7_u16 {
            let f = f32::from(n);
            let angle = (1.5 * f).to_radians();
            for (label, t, offset) in [
                ("orbit", 0.35, Quat::from_rotation_y(angle) * Vec3::Z * 92.),
                ("zoom", 0.35, Vec3::Z * (215. - f * 22.)),
                ("play", 0.09 + f * 1.6 / 30., Vec3::Z * 92.),
            ] {
                self.set(app, camera, label, t, TARGET, offset);
                capture(app, camera, &format!("{label}-{n}"));
            }
        }
        let world = app.world_mut();
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::new(25., 70., 2.));
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.24, 0.35, 0.5),
                unlit: true,
                ..default()
            });
        world.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_xyz(-13., 28., 24.),
        ));
        self.set(app, camera, "wall", 0.35, TARGET, Vec3::Z * 92.);
        capture(app, camera, "wall");
    }
}

#[test]
#[ignore = "Plan 33 supervised hardware outline controls, installed vanilla assets"]
fn hardware_outlines() {
    let pass = env::var("RWR_CAMERA_PASS").unwrap();
    let (mut app, camera) = start(VoxelRenderPreferences::default(), pass == "gpu");
    let size = match env::var("RWR_OUTLINE_HEIGHT").as_deref() {
        Ok("600") => SIZE,
        Ok("1080") => HD,
        _ => panic!("set RWR_OUTLINE_HEIGHT to 600 or 1080"),
    };
    if size != HD {
        resize(&mut app, camera, size);
    }
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    let mode = env::var("RWR_OUTLINE_MODE").unwrap_or_else(|_| "reference".to_owned());
    match mode.as_str() {
        "reference" => (),
        "main" => {
            app.sub_app_mut(RenderApp)
                .world_mut()
                .entity_mut(view)
                .insert(bevy_voxel_anim::diagnostics::MainOnlyBillboards);
        }
        _ => panic!("use reference or main"),
    }
    eprintln!("outline_mode,{mode}");
    let scene = Scene::grid(&mut app);
    eprintln!(
        "projection,{:?}",
        app.world().get::<Projection>(camera).unwrap()
    );
    let distance =
        crate::plugins::viewer::stress_test::Grid::new(scene.roots.len()).camera_distance();
    for (name, offset) in [
        ("single", Vec3::Z * 82.),
        ("full", GRID * distance),
        ("partial", GRID * (distance * 0.3)),
    ] {
        scene.set(&mut app, camera, name, 0.35, TARGET, offset);
        check(&app, camera, name);
        if pass == "visual" {
            capture(&mut app, camera, name);
        } else {
            for _ in 0..48 {
                app.update();
            }
            measure(&mut app, name, &pass);
        }
        check(&app, camera, name);
    }
    if pass == "visual" {
        scene.references(&mut app, camera);
    }
    gpu_benchmark::summary(&mut app, "outlines").unwrap();
}
