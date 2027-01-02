//! Compare the private raster with known geometry and the 7C.3 camera.
use super::{
    super::ownership::encodable,
    headless,
    readback::{Sample, samples},
    surfaces, target, update_until,
};
use crate::{
    VoxelPath, VoxelRenderStatus, VoxelSurfaceOpacity, components::AnimationPlayer,
    spawn_voxel_character_with_playback,
};
use bevy::{
    prelude::*,
    render::{RenderApp, sync_world::RenderEntity},
};
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};

#[test]
fn two_layer_ids_leave_zero_empty() {
    assert!(!encodable(0));
    assert!(encodable(u32::MAX / 2));
    assert!(!encodable(u32::MAX / 2 + 1));
}

pub(super) fn spawn(
    app: &mut App,
    model: Handle<VoxelModelAsset>,
    clips: Handle<VoxelAnimationAsset>,
    clip: &str,
    x: f32,
) -> Entity {
    let root = spawn_voxel_character_with_playback(
        &mut app.world_mut().commands(),
        model,
        clips,
        Transform::from_xyz(x, 0., 0.),
        AnimationPlayer {
            clip_name: clip.into(),
            playing: false,
            time: 0.,
            speed: 1.,
        },
    );
    app.world_mut().flush();
    root
}

pub(super) fn select(
    app: &mut App,
    camera: Entity,
    actor: Entity,
    opacity: f32,
) -> Vec<[Sample; 4]> {
    let draw = app.world().get::<Children>(actor).unwrap()[0];
    app.world_mut()
        .entity_mut(camera)
        .insert(VoxelSurfaceOpacity::uniform(actor, opacity));
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    update_until(app, |app| {
        surfaces(app).diverts(view, app.world().get::<RenderEntity>(draw).unwrap().id())
    });
    app.update();
    samples(app.sub_app(RenderApp).world(), &surfaces(app).views[&view])
}

pub(super) fn wait_for_draws(app: &mut App, camera: Entity, count: usize) {
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .is_some_and(|r| r.active() == Some(VoxelPath::ComputeDirect) && r.submitted() == count)
    });
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn selected_instance_owns_samples_even_at_zero_alpha() {
    let mut app = headless();
    let target = target(&mut app, 256, 256);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            Camera {
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            target,
            Msaa::Sample4,
            Transform::from_xyz(0., 1., 12.),
        ))
        .id();
    // Three points lie on the optical axis. Make only the front point transparent.
    let mut arm = crate::plugin_tests::arm();
    let front = arm
        .points
        .iter()
        .position(|p| p.position.as_ivec3() == IVec3::new(0, 1, 1))
        .unwrap();
    arm.points[front].color.alpha = 0.;
    let model = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(arm);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(crate::plugin_tests::clips());
    let a = spawn(&mut app, model.clone(), clips.clone(), "swing", 0.);
    // Leave room for the rear row's outline under perspective projection.
    let b = spawn(&mut app, model, clips, "swing", 5.);
    wait_for_draws(&mut app, camera, 2);
    let centre = 128 * 256 + 128;
    let first = select(&mut app, camera, a, 1.);
    let pixels = super::capture_draws(&mut app, camera, 2);
    assert_eq!(&pixels[centre * 4..centre * 4 + 4], &[0, 0, 0, 0]);
    for sample in first[centre] {
        assert_eq!(sample.owner as usize, 1 + 2 * front);
        assert!((sample.depth - 0.1 / 11.).abs() < 1e-6);
    }
    let zero = select(&mut app, camera, a, 0.);
    assert_eq!(first.iter().zip(&zero).filter(|(a, b)| a != b).count(), 0);
    let second = select(&mut app, camera, b, 0.5);
    assert!(
        second[centre]
            .iter()
            .all(|s| s.owner == 0 && s.depth.to_bits() == 0)
    );
    assert!(second.iter().flatten().any(|s| s.owner != 0));
    assert!(
        first
            .iter()
            .zip(&second)
            .all(|(a, b)| a.iter().all(|s| s.owner == 0) || b.iter().all(|s| s.owner == 0))
    );
}

pub(super) fn vanilla(name: &str) -> String {
    let dir = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
        .join("media/packages/vanilla/models");
    std::fs::read_to_string(dir.join(name)).unwrap()
}

pub(super) fn reference_camera(app: &mut App) -> Entity {
    use bevy::render::render_resource::TextureUsages;
    let target = target(app, 512, 512);
    app.world_mut()
        .spawn((
            Camera3d {
                depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            target,
            Msaa::Sample4,
            Transform::from_xyz(0., 29., 108.),
            Projection::Perspective(PerspectiveProjection {
                fov: 38f32.to_radians(),
                near: 0.1,
                far: 1000.,
                ..default()
            }),
        ))
        .id()
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter and RWR_DIR with the vanilla cowboy"]
fn cowboy_surface_matches_posed_centres() {
    let cowboy = bevy_rwr_assets::parse_voxel_model(&vanilla("soldier_cowboy_pink.xml")).unwrap();
    let clips = bevy_rwr_assets::parse_animation_asset(&vanilla("soldier_animations.xml")).unwrap();
    let mut app = headless();
    let camera = reference_camera(&mut app);
    let model = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(cowboy);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(clips);
    let actor = spawn(&mut app, model.clone(), clips, "running", 0.);
    wait_for_draws(&mut app, camera, 1);
    let opaque = super::capture(&mut app, camera);
    let pixels = select(&mut app, camera, actor, 1.);
    super::assert_unchanged(&mut app, camera, &opaque);
    let pose = app
        .world()
        .get::<crate::components::SkeletonData>(actor)
        .unwrap();
    let model = app
        .world()
        .resource::<Assets<VoxelModelAsset>>()
        .get(&model)
        .unwrap();
    let mut layers = [0usize; 2];
    for sample in pixels.iter().flatten() {
        if sample.owner == 0 {
            assert_eq!(sample.depth.to_bits(), 0);
            continue;
        }
        let item = sample.owner - 1;
        let layer = (item & 1) as usize;
        layers[layer] += 1;
        let point = model.points[(item >> 1) as usize];
        let centre = pose.skin_matrices[point.bone_index as usize]
            .transform_point3(point.position.as_vec3());
        let bias = [0., 2.5][layer];
        let expected = 0.1 / (108. - centre.z + bias);
        assert!(
            (sample.depth - expected).abs() < 1e-8,
            "{sample:?}, expected {expected}"
        );
    }
    assert!(layers.iter().all(|&n| n > 0));
    let edge = pixels
        .iter()
        .position(|p| p.iter().any(|s| s.owner == 0) && p.iter().any(|s| s.owner != 0))
        .unwrap();
    eprintln!("Main/outline samples {layers:?}");
    for (x, y) in [(260, 94), (266, 215), (edge % 512, edge / 512)] {
        eprintln!("({x},{y}) {:?}", pixels[y * 512 + x]);
    }
    // Optional 7C.3 replay. The raw alpha channel is the resolved coverage
    // of the isolated character, before PNG conversion to straight alpha.
    if let Some(path) = std::env::var_os("RWR_SURFACE_REFERENCE") {
        let reference = std::fs::read(path).unwrap();
        assert_eq!(reference.len(), pixels.len() * 4);
        let mismatches = pixels
            .iter()
            .zip(reference.as_chunks::<4>().0)
            .filter(|(p, rgba)| {
                let covered = p.iter().filter(|s| s.owner != 0).count();
                (covered * 255).abs_diff(usize::from(rgba[3]) * 4) > 4
            })
            .count();
        assert_eq!(mismatches, 0, "Pixels with different sample coverage");
    }
}
