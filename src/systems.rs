use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera_controller::free_camera::FreeCamera;
use bevy::mesh::Indices;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MeshMaterial3d};
use bevy::prelude::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::*;
use bevy::shader::ShaderRef;

use crate::assets::*;
use crate::components::*;
use crate::resources::*;

// ----------------------------------------------
// Material & Uniforms
// ----------------------------------------------

#[derive(Clone, ShaderType)]
pub struct SkinnedUniforms {
    pub bones: [Mat4; MAX_BONES],
    pub outline_color: Vec4,
    pub point_size: f32,
    pub outline_offset: f32,
    pub outline_mode: u32,
    pub _pad: f32,
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
            bones: [Mat4::IDENTITY; MAX_BONES],
            outline_color: Vec4::new(0.05, 0.05, 0.05, 1.0),
            point_size: 1.4,
            outline_offset: 0.25,
            outline_mode: 0,
            _pad: 0.0,
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinnedBillboardMaterial {
    #[uniform(0)]
    pub uniforms: SkinnedUniforms,
}

impl Material for SkinnedBillboardMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/skinned_billboard.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/skinned_billboard.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

// ----------------------------------------------
// Mesh construction
// ----------------------------------------------

pub fn build_voxel_billboard_mesh(points: &[VoxelPoint]) -> Mesh {
    let n = points.len();
    let mut positions = Vec::with_capacity(n * 4);
    let mut uv0s = Vec::with_capacity(n * 4);
    let mut uv1s = Vec::with_capacity(n * 4);
    let mut colors = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);

    for (i, point) in points.iter().enumerate() {
        let base = (i * 4) as u32;
        let pos = [point.position.x, point.position.y, point.position.z];
        let col = [
            point.color.red,
            point.color.green,
            point.color.blue,
            point.color.alpha,
        ];
        let bone = [point.bone_index as f32, 0.0];

        positions.extend_from_slice(&[pos; 4]);
        uv0s.extend_from_slice(&[[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]]);
        uv1s.extend_from_slice(&[bone; 4]);
        colors.extend_from_slice(&[col; 4]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0s);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv1s);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

// ----------------------------------------------
// Animation system
// ----------------------------------------------

pub fn animate_skeletons(
    time: Res<Time>,
    models: Res<ModelLibrary>,
    model_assets: Res<Assets<VoxelModelAsset>>,
    anim_asset_handle: Res<GlobalAnimationAsset>,
    anim_assets: Res<Assets<VoxelAnimationAsset>>,
    mut query: Query<(&mut SkeletonData, &mut AnimationPlayer, &ModelInstance)>,
) {
    let Some(anim_asset) = anim_assets.get(&anim_asset_handle.0) else {
        return;
    };

    for (mut skeleton_data, mut anim_player, instance) in query.iter_mut() {
        let Some(model_handle) = models.models.get(&instance.model_name) else {
            continue;
        };
        let Some(model_asset) = model_assets.get(model_handle) else {
            continue;
        };
        let Some(&clip_idx) = anim_asset.name_to_index.get(&anim_player.clip_name) else {
            continue;
        };
        let clip = &anim_asset.clips[clip_idx];

        let keyframes = &clip.keyframes;
        if keyframes.is_empty() {
            continue;
        }

        if anim_player.playing {
            let delta = time.delta_secs() * anim_player.speed * clip.speed;
            if clip.looped && clip.end_time > 0.0 {
                anim_player.time = (anim_player.time + delta).rem_euclid(clip.end_time);
            } else if clip.end_time > 0.0 {
                let next_time = anim_player.time + delta;
                if delta >= 0.0 && next_time >= clip.end_time {
                    anim_player.time = clip.end_time;
                    anim_player.playing = false;
                } else if delta < 0.0 && next_time <= 0.0 {
                    anim_player.time = 0.0;
                    anim_player.playing = false;
                } else {
                    anim_player.time = next_time.clamp(0.0, clip.end_time);
                }
            } else {
                anim_player.time = (anim_player.time + delta).max(0.0);
            }
        }

        let after = keyframes.partition_point(|frame| frame.time <= anim_player.time);
        let (frame0, frame1, frac) = if keyframes.len() == 1 {
            (&keyframes[0], &keyframes[0], 0.0)
        } else if after == 0 {
            if clip.looped && clip.end_time > 0.0 {
                let last = keyframes.last().unwrap();
                let first = &keyframes[0];
                let span = (clip.end_time - last.time + first.time).max(1e-6);
                let elapsed = clip.end_time - last.time + anim_player.time;
                (last, first, (elapsed / span).clamp(0.0, 1.0))
            } else {
                (&keyframes[0], &keyframes[0], 0.0)
            }
        } else if after < keyframes.len() {
            let frame0 = &keyframes[after - 1];
            let frame1 = &keyframes[after];
            let span = (frame1.time - frame0.time).max(1e-6);
            (
                frame0,
                frame1,
                ((anim_player.time - frame0.time) / span).clamp(0.0, 1.0),
            )
        } else if clip.looped && clip.end_time > keyframes.last().unwrap().time {
            let last = keyframes.last().unwrap();
            let first = &keyframes[0];
            let span = (clip.end_time - last.time + first.time).max(1e-6);
            (
                last,
                first,
                ((anim_player.time - last.time) / span).clamp(0.0, 1.0),
            )
        } else {
            let last = keyframes.last().unwrap();
            (last, last, 0.0)
        };

        update_bones_from_interpolated_positions(
            &mut skeleton_data,
            &frame0.positions,
            &frame1.positions,
            frac,
            model_asset,
        );
    }
}

fn update_bones_from_interpolated_positions(
    skeleton_data: &mut SkeletonData,
    positions0: &[Vec3],
    positions1: &[Vec3],
    fraction: f32,
    model_asset: &VoxelModelAsset,
) {
    if positions0.len() != model_asset.particle_count
        || positions1.len() != model_asset.particle_count
    {
        error_once!(
            "Animation frame position counts {} and {} do not match model particle count {}",
            positions0.len(),
            positions1.len(),
            model_asset.particle_count
        );
        return;
    }

    for (bone_idx, &(idx_a, idx_b)) in model_asset.stick_particle_indices.iter().enumerate() {
        let pos_a = positions0[idx_a].lerp(positions1[idx_a], fraction);
        let pos_b = positions0[idx_b].lerp(positions1[idx_b], fraction);
        let rest_dir = model_asset.bone_rest_dirs[bone_idx];
        let anim_dir = (pos_b - pos_a).try_normalize().unwrap_or(rest_dir);
        let rot = Quat::from_rotation_arc(rest_dir, anim_dir);
        skeleton_data.bone_matrices[bone_idx] =
            Mat4::from_translation(pos_a) * Mat4::from_quat(rot);
    }
}

// ----------------------------------------------
// Material update system
// ----------------------------------------------

pub fn update_skinned_materials(
    models: Res<ModelLibrary>,
    model_assets: Res<Assets<VoxelModelAsset>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    skeleton_query: Query<&SkeletonData>,
    mesh_query: Query<(
        &SkeletonRef,
        &MeshMaterial3d<SkinnedBillboardMaterial>,
        &ModelInstance,
    )>,
) {
    for (skeleton_ref, mat_handle, instance) in mesh_query.iter() {
        let Ok(skeleton_data) = skeleton_query.get(skeleton_ref.0) else {
            continue;
        };
        let Some(model_handle) = models.models.get(&instance.model_name) else {
            continue;
        };
        let Some(model_asset) = model_assets.get(model_handle) else {
            continue;
        };
        let Some(mut material) = materials.get_mut(&mat_handle.0) else {
            continue;
        };

        for i in 0..MAX_BONES {
            material.uniforms.bones[i] =
                skeleton_data.bone_matrices[i] * model_asset.inverse_bind_poses[i];
        }
    }
}

// ----------------------------------------------
// Spawning & setup
// ----------------------------------------------

pub fn spawn_instances_if_ready(
    mut commands: Commands,
    models: Res<ModelLibrary>,
    model_assets: Res<Assets<VoxelModelAsset>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut spawned: Local<bool>,
) {
    if *spawned {
        return;
    }

    let Some(model_handle) = models.models.get("soldier_agent_female_xmas") else {
        return;
    };
    let Some(model_asset) = model_assets.get(model_handle) else {
        return;
    };
    if model_asset.points.is_empty() {
        error!("Point cloud is empty!");
        return;
    }

    info!("Spawning soldier with {} voxels", model_asset.points.len());
    let mesh_handle = meshes.add(build_voxel_billboard_mesh(&model_asset.points));

    let main_mat_handle = materials.add(SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            outline_mode: 0,
            ..default()
        },
    });

    let outline_mat_handle = materials.add(SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            outline_mode: 1,
            ..default()
        },
    });

    let skeleton_entity = commands
        .spawn((
            SkeletonData::default(),
            AnimationPlayer {
                clip_name: "walking".to_string(),
                time: 0.0,
                playing: true,
                speed: 1.0,
            },
            ModelInstance {
                model_name: "soldier_agent_female_xmas".to_string(),
            },
            Transform::IDENTITY,
            Visibility::default(),
        ))
        .id();

    let skeleton_ref = SkeletonRef(skeleton_entity);

    // Outline pass (rendered first on layer 1 so it stays behind the main pass)
    commands.spawn((
        Mesh3d(mesh_handle.clone()),
        MeshMaterial3d(outline_mat_handle),
        skeleton_ref.clone(),
        ModelInstance {
            model_name: "soldier_agent_female_xmas".to_string(),
        },
        Transform::default(),
        NoFrustumCulling,
        RenderLayers::layer(1),
        ChildOf(skeleton_entity),
    ));

    // Main voxel pass (rendered second on layer 0 with a fresh depth buffer)
    commands.spawn((
        Mesh3d(mesh_handle),
        MeshMaterial3d(main_mat_handle),
        skeleton_ref,
        ModelInstance {
            model_name: "soldier_agent_female_xmas".to_string(),
        },
        Transform::default(),
        NoFrustumCulling,
        RenderLayers::layer(0),
        ChildOf(skeleton_entity),
    ));

    *spawned = true;
}

pub fn setup_assets_and_libraries(mut commands: Commands, asset_server: Res<AssetServer>) {
    let agent_model_handle: Handle<VoxelModelAsset> =
        asset_server.load("embedded://animatrwr/assets/agent.model");
    let agent_xmas_model_handle: Handle<VoxelModelAsset> =
        asset_server.load("embedded://animatrwr/assets/soldier_agent_female_xmas.model");
    let soldier_anim_handle: Handle<VoxelAnimationAsset> =
        asset_server.load("embedded://animatrwr/assets/soldier.animations");

    let mut model_lib = ModelLibrary::default();
    model_lib
        .models
        .insert("agent".to_string(), agent_model_handle);
    model_lib.models.insert(
        "soldier_agent_female_xmas".to_string(),
        agent_xmas_model_handle,
    );

    info!("Loaded {} models", &model_lib.models.len());
    commands.insert_resource(model_lib);
    commands.insert_resource(GlobalAnimationAsset(soldier_anim_handle));
}

pub fn setup_scene(mut commands: Commands) {
    commands.insert_resource(ClearColor(Color::srgb(0.10, 0.10, 0.12)));

    // Main camera (layer 0): renders after the outline pass without clearing color,
    // using a cleared depth buffer so outline depth never occludes main pass voxels.
    let main_camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: 0,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            RenderLayers::layer(0),
            Transform::from_xyz(55.0, 38.0, 85.0).looking_at(Vec3::new(0.0, 28.0, 0.0), Vec3::Y),
            FreeCamera {
                sensitivity: 0.2,
                friction: 25.0,
                walk_speed: 30.0,
                run_speed: 90.0,
                ..default()
            },
        ))
        .id();

    // Outline camera (layer 1): renders first and clears the color buffer.
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderLayers::layer(1),
        Transform::IDENTITY,
        ChildOf(main_camera),
    ));
}
