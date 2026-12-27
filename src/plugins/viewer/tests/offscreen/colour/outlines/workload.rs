//! Plan 25 Stage 1. Reuse Plan 33's cameras and frozen clip times. The
//! hardware decides coverage and depth. CPU projection only measures width
//! and separates offscreen squares from squares that miss every sample.
use super::*;
use bevy_voxel_anim::{
    VoxelFallback,
    components::SkinnedBillboard,
    diagnostics::{HardwareFrame, VisibilityProbe},
    prelude::{
        AnimationSet, VoxelAnimationAsset, VoxelModelAsset, spawn_voxel_character_with_playback,
    },
};
use std::{fs, io::Write, path::Path};

fn save(app: &App, camera: Entity, frame: &HardwareFrame, path: &Path) {
    fs::create_dir(path).unwrap();
    let world = app.world();
    let view = world.get::<Camera>(camera).unwrap();
    let size = view.physical_viewport_size().unwrap();
    let projection = view.clip_from_view();
    let camera_from_world = world
        .get::<GlobalTransform>(camera)
        .unwrap()
        .to_matrix()
        .inverse();
    let half = size.as_vec2() * 0.5;
    let focal = half.y * projection.y_axis.y;
    let models = world.resource::<Assets<VoxelModelAsset>>();
    let catalog = world.resource::<LoadedCatalog>();
    let mut draws = fs::File::create_new(path.join("draws.csv")).unwrap();
    writeln!(draws, "slot,actor,model,time,points").unwrap();
    let mut points =
        std::io::BufWriter::new(fs::File::create_new(path.join("points.bin")).unwrap());
    for draw in &frame.draws {
        let child = world.get::<SkinnedBillboard>(draw.entity).unwrap();
        let root = child.skeleton;
        let model = models.get(&child.model).unwrap();
        assert_eq!(model.points.len(), draw.hits.len());
        let name = &catalog
            .models
            .iter()
            .find(|(_, h)| h == &child.model)
            .unwrap()
            .0;
        let time = world.get::<AnimationPlayer>(root).unwrap().time;
        writeln!(
            draws,
            "{},{},{name},{time},{}",
            draw.slot,
            root.to_bits(),
            draw.hits.len()
        )
        .unwrap();
        let skin = &world.get::<SkeletonData>(root).unwrap().skin_matrices;
        let transform = camera_from_world
            * world
                .get::<GlobalTransform>(draw.entity)
                .unwrap()
                .to_matrix();
        let uniforms = world.get::<SkinnedUniforms>(draw.entity).unwrap();
        assert_eq!(
            (
                uniforms.point_size,
                uniforms.outline_offset,
                uniforms.outline_depth_offset
            ),
            (1.5, 0.2, 2.5)
        );
        for (point, hits) in model.points.iter().zip(&draw.hits) {
            let posed = skin[point.bone_index as usize]
                .transform_point3(point.position.as_ivec3().as_vec3());
            let clip = projection * (transform * posed.extend(1.));
            // The fixed cameras keep every point between the near and far planes.
            assert!(clip.w > 0. && (0.0..=clip.w).contains(&clip.z));
            let scale = focal / clip.w;
            let edge = (clip.xy().abs() / clip.w - Vec2::ONE) * half;
            let outside = edge.max_element() >= 0.95 * scale;
            // Two u32 hit counts plus signed f32 main width. Negative means
            // the wider outline is entirely outside the viewport as well.
            let width = if outside { -1.5 * scale } else { 1.5 * scale };
            for word in [hits[0], hits[1], width.to_bits()] {
                points.write_all(&word.to_le_bytes()).unwrap();
            }
        }
    }
    points.flush().unwrap();
    for (name, plane) in [("owners", &frame.owners), ("depth", &frame.depths)] {
        assert_eq!(plane.len(), (size.x * size.y * 4) as usize);
        let bytes: Vec<_> = plane.iter().flat_map(|v| v.to_le_bytes()).collect();
        fs::write(path.join(format!("{name}.bin")), bytes).unwrap();
    }
}

fn capture_pose(app: &mut App, camera: Entity, out: &Path, name: &str, main_only: bool) {
    gpu_benchmark::supervision::admit(app, name).unwrap();
    app.world_mut()
        .resource_mut::<VisibilityProbe>()
        .capture_hardware(main_only);
    for _ in 0..120 {
        app.update();
        if let Some(frame) = app.world().resource::<VisibilityProbe>().hardware_frame() {
            let status = app
                .world()
                .resource::<VoxelRenderStatus>()
                .view(camera)
                .unwrap();
            assert_eq!(status.active(), Some(VoxelPath::ComputeDirect));
            assert_eq!(frame.draws.len(), status.submitted());
            assert_eq!(status.expected, frame.draws.len());
            assert!(!frame.draws.is_empty());
            eprintln!("workload,{name},{}", frame.draws.len());
            save(app, camera, frame, &out.join(name));
            return;
        }
    }
    panic!("hardware replay timed out at {name}");
}

fn stagger(app: &mut App, scene: &Scene, step: u16) {
    let world = app.world_mut();
    let set = &world.get::<AnimationSet>(scene.agent).unwrap().0;
    let lib = world
        .resource::<Assets<VoxelAnimationAsset>>()
        .get(set)
        .unwrap();
    let clip = &lib.clips[lib.name_to_index["running"]];
    let (duration, speed) = (clip.end_time, clip.speed);
    let count = f32::from(u16::try_from(scene.roots.len()).unwrap());
    eprintln!("running,{duration},{speed},step,{step}");
    for &(root, _) in &scene.roots {
        let model = &world.get::<VoxelModelRef>(root).unwrap().0;
        let rank = world
            .resource::<LoadedCatalog>()
            .models
            .iter()
            .position(|(_, h)| h == model)
            .unwrap();
        let phase = f32::from(u16::try_from(rank).unwrap()) / count;
        world.get_mut::<AnimationPlayer>(root).unwrap().time =
            (0.35 + phase * duration + f32::from(step) * speed / 30.).rem_euclid(duration);
    }
    for _ in 0..4 {
        app.update();
    }
}

#[test]
#[ignore = "Plan 25 supervised visibility audit, installed vanilla assets"]
fn hardware_workload() {
    let out = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
    let size = match env::var("RWR_OUTLINE_HEIGHT").unwrap().as_str() {
        "600" => SIZE,
        "1080" => HD,
        _ => panic!("unsupported viewport"),
    };
    let prefs =
        VoxelRenderPreferences::new(VoxelPath::ComputeDirect, VoxelFallback::RequireRequested);
    let (mut app, camera) = start_with(prefs, false, |app| {
        app.insert_resource(VisibilityProbe::new(size, 8));
    });
    if size != HD {
        resize(&mut app, camera, size);
    }
    let scene = Scene::grid(&mut app);
    let catalog = app.world().resource::<LoadedCatalog>();
    let models = app.world().resource::<Assets<VoxelModelAsset>>();
    let total: usize = catalog
        .models
        .iter()
        .map(|(_, h)| models.get(h).unwrap().points.len())
        .sum();
    eprintln!(
        "points,{total},projection,{:?}",
        app.world().get::<Projection>(camera).unwrap()
    );
    assert_eq!((scene.roots.len(), total), (274, 577_013));
    fs::create_dir(&out).unwrap();
    let distance =
        crate::plugins::viewer::stress_test::Grid::new(scene.roots.len()).camera_distance();
    for (label, offset) in [
        ("near", Vec3::Z * 82.),
        ("full", GRID * distance),
        ("partial", GRID * (distance * 0.3)),
    ] {
        scene.set(&mut app, camera, label, 0.35, TARGET, offset);
        capture_pose(&mut app, camera, &out, label, false);
        capture_pose(&mut app, camera, &out, &format!("{label}-main"), true);
        if label == "near" {
            capture_pose(&mut app, camera, &out, "repeat", false);
        }
        if label == "full" {
            for step in [0, 1] {
                stagger(&mut app, &scene, step);
                capture_pose(
                    &mut app,
                    camera,
                    &out,
                    &format!("independent-{step}"),
                    false,
                );
            }
        }
    }
    scene.set(
        &mut app,
        camera,
        "crossed",
        0.1,
        Vec3::Y * 26.,
        Vec3::new(-72., 0., 40.),
    );
    capture_pose(&mut app, camera, &out, "crossed", false);
    let world = app.world_mut();
    let model = world.get::<VoxelModelRef>(scene.agent).unwrap().0.clone();
    let set = world.get::<AnimationSet>(scene.agent).unwrap().0.clone();
    let mut player = world.get::<AnimationPlayer>(scene.agent).unwrap().clone();
    player.time = 0.35;
    let other = spawn_voxel_character_with_playback(
        &mut world.commands(),
        model,
        set,
        Transform::from_xyz(8., 0., -5.),
        player,
    );
    for _ in 0..20 {
        app.update();
    }
    capture_pose(&mut app, camera, &out, "twins", false);
    for actor in [scene.agent, other] {
        app.world_mut().entity_mut(actor).insert(Visibility::Hidden);
    }
    for _ in 0..12 {
        app.update();
    }
    let report = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap();
    assert_eq!(report.submitted(), 0);
    assert_eq!(report.expected, 0);
    capture(&mut app, camera, "empty");
    gpu_benchmark::summary(&mut app, "hardware workload").unwrap();
}
