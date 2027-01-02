//! Actors and ordinary opaque or translucent Bevy meshes used by camera tests.
use super::screenshot;
use crate::BillboardDraw;
use bevy::{core_pipeline::Skybox, prelude::*};
use bevy_rwr_assets::{
    AnimationClip, VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use std::path::PathBuf;

pub(in crate::render) fn running_cowboy() -> (VoxelModelAsset, AnimationClip) {
    let root =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let xml = |name| std::fs::read_to_string(root.join(format!("{name}.xml"))).unwrap();
    let model = parse_voxel_model(&xml("soldier_cowboy_pink")).unwrap();
    let anim = parse_animation_asset(&xml("soldier_animations")).unwrap();
    let clip = &anim.clips[anim.name_to_index["running"]];
    (model, clip.clone())
}

pub(in crate::render) fn spawn_actor(
    app: &mut App,
    model: VoxelModelAsset,
    clip: AnimationClip,
    time: f32,
) -> Entity {
    let transform = Transform::from_translation(-model.rest_pose_center);
    let clips = VoxelAnimationAsset {
        clips: vec![clip],
        name_to_index: [("running".into(), 0)].into_iter().collect(),
    };
    let world = app.world_mut();
    let asset = world.resource_mut::<Assets<VoxelModelAsset>>().add(model);
    let anim = world
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(clips);
    crate::spawn_voxel_character_with_playback(
        &mut world.commands(),
        asset,
        anim,
        transform,
        crate::components::AnimationPlayer {
            clip_name: "running".into(),
            time,
            playing: false,
            speed: 1.,
        },
    )
}

pub(in crate::render) fn child(app: &App, root: Entity) -> Entity {
    app.world()
        .get::<Children>(root)
        .unwrap()
        .iter()
        .find(|id| app.world().get::<BillboardDraw>(*id).is_some())
        .unwrap()
}

pub(in crate::render) fn skybox(app: &mut App, cam: Entity) {
    let mut image = Image::new_fill(
        wgpu::Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 6,
        },
        wgpu::TextureDimension::D2,
        &[0, 32, 96, 255],
        wgpu::TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    image.texture_view_descriptor = Some(wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..default()
    });
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().entity_mut(cam).insert(Skybox {
        image: Some(handle),
        brightness: 500.,
        ..default()
    });
}

pub(in crate::render) fn panel(
    app: &mut App,
    translation: Vec3,
    colour: Color,
    blend: bool,
) -> Entity {
    let w = app.world_mut();
    let mesh = w
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(256., 256.));
    let material = w
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: colour,
            unlit: true,
            alpha_mode: if blend {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        });
    w.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_translation(translation),
    ))
    .id()
}

// An independently compiled Bevy material or skybox can lag camera setup.
pub(in crate::render) fn ready(app: &mut App, cam: Entity, ok: impl Fn(&[u8]) -> bool) -> Vec<u8> {
    for attempt in 0..50 {
        let pixels = screenshot(app, cam);
        if attempt == 49 {
            eprintln!(
                "missing panel: corner {:?}, centre {:?}",
                &pixels[..4],
                &pixels[pixels.len() / 8 * 4..][..4]
            );
        }
        if ok(&pixels) {
            return pixels;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("missing mesh or skybox");
}
