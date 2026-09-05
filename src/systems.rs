use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::mesh::{Indices, MeshVertexBufferLayoutRef, MeshVertexAttribute};
use bevy::camera::visibility::RenderLayers;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MeshMaterial3d};
use bevy::asset::RenderAssetUsages;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
// use bevy::core_pipeline::core_3d::
use std::collections::HashMap;
// use std::io::pipe;
use crate::assets::*;
use crate::components::*;
use crate::resources::*;

// ----------------------------------------------
// Uniforms
// ----------------------------------------------

#[derive(Clone, ShaderType)]
pub struct SkinnedUniforms {
    bones: [Mat4; 17],
    point_size: f32,
    outline_color: Vec4,
    outline_offset: f32,
    outline_mode: u32,
    _pad: Vec3,
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
            bones: [Mat4::IDENTITY; 17],
            point_size: 0.5,
            outline_color: Vec4::new(0.0, 0.0, 0.0, 1.0),
            outline_offset: 0.05,
            outline_mode: 0,
            _pad: Vec3::ZERO,
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinnedBillboardMaterial {
    #[uniform(100)] 
    pub uniforms: SkinnedUniforms,
    #[storage(101, read_only)]
    // pub point_cloud: Vec<GpuPointVertex>,
    pub point_cloud: Handle<ShaderBuffer>
}


impl Material for SkinnedBillboardMaterial {
    fn vertex_shader() -> ShaderRef {
        // "shaders/skinned_billboard.wgsl".into()
        "shaders/debug.wgsl".into()
    }
    fn fragment_shader() -> ShaderRef {
        // "shaders/skinned_billboard.wgsl".into()
        "shaders/debug.wgsl".into()
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.topology = PrimitiveTopology::TriangleList;
        Ok(())
    }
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
    // Early return if the animation asset hasn't loaded yet
    let anim_asset = match anim_assets.get(&anim_asset_handle.0) {
        Some(a) => a,
        None => {
            dbg!("Animation asset not loaded yet...");
            return;
        },
    };

    for (mut skeleton_data, mut anim_player, instance) in query.iter_mut() {
        if !anim_player.playing {
            continue;
        }

        let model_handle = match models.models.get(&instance.model_name) {
            Some(h) => h,
            None => continue,
        };
        let model_asset = match model_assets.get(model_handle) {
            Some(a) => a,
            None => continue,
        };

        let clip_idx = match anim_asset.name_to_index.get(&anim_player.clip_name) {
            Some(idx) => idx,
            None => continue,
        };
        let clip = &anim_asset.clips[*clip_idx];

        anim_player.time += time.delta_secs() * anim_player.speed;
        if anim_player.time >= clip.end_time {
            if clip.looped {
                anim_player.time %= clip.end_time;
            } else {
                anim_player.time = clip.end_time;
                anim_player.playing = false;
            }
        }

        let keyframes = &clip.keyframes;
        if keyframes.len() < 2 {
            continue;
        }

        // Find the two keyframes surrounding the current time
        let mut i = 0;
        while i < keyframes.len() - 1 && keyframes[i + 1].time < anim_player.time {
            i += 1;
        }
        let next = i + 1;
        if next >= keyframes.len() {
            // Use last frame
            update_skeleton_from_frame(&mut skeleton_data, keyframes.last().unwrap(), model_asset);
            continue;
        }

        let t0 = keyframes[i].time;
        let t1 = keyframes[next].time;
        let frac = ((anim_player.time - t0) / (t1 - t0)).clamp(0.0, 1.0);

        let frame0 = &keyframes[i];
        let frame1 = &keyframes[next];

        // Build a map from particle ID to interpolated position
        let particle_ids = &model_asset.particle_ids_in_order;
        let pos0 = &frame0.positions;
        let pos1 = &frame1.positions;

        // Ensure we have the same number of positions as particles
        if pos0.len() != particle_ids.len() || pos1.len() != particle_ids.len() {
            // Log a warning if mismatch
            eprintln!(
                "Frame position count mismatch: {} vs {} vs {}",
                pos0.len(),
                pos1.len(),
                particle_ids.len()
            );
            continue;
        }

        let mut current_positions = HashMap::new();
        for (idx, &particle_id) in particle_ids.iter().enumerate() {
            let interp = pos0[idx].lerp(pos1[idx], frac);
            current_positions.insert(particle_id, interp);
        }

        // Update bone matrices using the positions
        for (bone_idx, stick) in model_asset.sticks.iter().enumerate() {
            if bone_idx >= 17 { break; }
            if let Some(parent_pos) = current_positions.get(&stick.a) {
                skeleton_data.bone_matrices[bone_idx] = Mat4::from_translation(*parent_pos);
            }
        }
    }
}

fn update_skeleton_from_frame(skeleton_data: &mut SkeletonData, frame: &Keyframe, model: &VoxelModelAsset) {
    let particle_ids = &model.particle_ids_in_order;
    let positions = &frame.positions;

    if positions.len() != particle_ids.len() {
        eprintln!(
            "Frame position count mismatch: {} vs {}",
            positions.len(),
            particle_ids.len()
        );
        return;
    }

    let mut current_positions = HashMap::new();
    for (idx, &particle_id) in particle_ids.iter().enumerate() {
        current_positions.insert(particle_id, positions[idx]);
    }

    for (bone_idx, stick) in model.sticks.iter().enumerate() {
        if bone_idx >= 17 { break; }
        if let Some(pos) = current_positions.get(&stick.a) {
            skeleton_data.bone_matrices[bone_idx] = Mat4::from_translation(*pos);
        }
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
    mesh_query: Query<(&SkeletonRef, &MeshMaterial3d<SkinnedBillboardMaterial>, &ModelInstance)>,
) {
    for (skeleton_ref, mat_material, instance) in mesh_query.iter() {
        let skeleton_data = skeleton_query.get(skeleton_ref.0)
            .expect("Skeleton entity missing SkeletonData");

        let model_handle = models.models.get(&instance.model_name)
            .expect("Model not found in library");
        let model_asset = model_assets.get(model_handle)
            .expect("Model asset not loaded");

        let mut material = materials.get_mut(&mat_material.0)
            .expect("Material not found");

        for i in 0..17 {
            material.uniforms.bones[i] = skeleton_data.bone_matrices[i] * model_asset.inverse_bind_poses[i];
        }
    }
}

// ----------------------------------------------
// Spawning system
// ----------------------------------------------

use bevy::render::render_resource::{VertexFormat};

pub fn spawn_instances_if_ready(
    mut commands: Commands,
    models: Res<ModelLibrary>,
    model_assets: Res<Assets<VoxelModelAsset>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    // mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut shaders: ResMut<Assets<ShaderBuffer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut spawned: Local<bool>,
) {
    if *spawned { return; }

    let model_handle = match models.models.get("soldier_female") {
        Some(h) => h,
        None => return,
    };
    let model_asset = match model_assets.get(model_handle) {
        Some(a) => a,
        None => return,
    };

    let point_cloud = model_asset.point_cloud.clone();
    let num_points = point_cloud.len();

    if num_points == 0 {
        error!("Point cloud is empty!");
        return;
    }
    info!("Spawning with {} points", num_points);

    // --------------------------------------------------------------
    // Create expanded mesh: one quad per point
    // --------------------------------------------------------------
    let mut positions = Vec::with_capacity(num_points * 4);
    let mut indices = Vec::with_capacity(num_points * 6);
    let mut point_indices = Vec::with_capacity(num_points * 4);

    for i in 0..num_points {
        let base = (i * 4) as u32;
        // Quad vertices (unit square centered at origin)
        positions.extend_from_slice(&[
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [-0.5, 0.5, 0.0],
            [0.5, 0.5, 0.0],
        ]);
        point_indices.extend_from_slice(&[i as u32; 4]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    info!("Mesh has {} vertices and {} indices", positions.len(), indices.len());
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);

    // Custom attribute for point index (per-vertex)
    let point_index_attr = MeshVertexAttribute::new("point_index", 4, VertexFormat::Uint32);
    mesh.insert_attribute(point_index_attr, point_indices);
    mesh.insert_indices(Indices::U32(indices));

    let mesh_handle = meshes.add(mesh);

    // let test_material = std_materials.add(StandardMaterial {
    //     base_color: Color::WHITE,
    //     ..default()
    // });

    let buffer_asset = ShaderBuffer::from(point_cloud);
    let buffer_handle = shaders.add(buffer_asset);

    // --------------------------------------------------------------
    // Materials – large point size for visibility
    // --------------------------------------------------------------
    let main_material = SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            point_size: 1.0,
            outline_mode: 0,
            ..default()
        },
        point_cloud: buffer_handle.clone(),
    };
    let main_mat_handle = materials.add(main_material);

    let outline_material = SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            point_size: 1.0,
            outline_color: Vec4::new(0.0, 1.0, 0.0, 1.0),
            outline_offset: 0.2,
            outline_mode: 1,
            ..default()
        },
        point_cloud: buffer_handle,
    };
    let outline_mat_handle = materials.add(outline_material);

    // --------------------------------------------------------------
    // Spawn entities
    // --------------------------------------------------------------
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
                model_name: "soldier_female".to_string(),
            },
            Transform::from_xyz(0.0, 2.0, 0.0),
        ))
        .id();

    let skeleton_ref = SkeletonRef(skeleton_entity);

    // Outline child
    commands
        .spawn((
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(outline_mat_handle),
            // MeshMaterial3d(test_material),
            skeleton_ref.clone(),
            Transform::default(),
            RenderLayers::layer(0),
        ))
        .set_parent_in_place(skeleton_entity);

    // Main child
    commands
        .spawn((
            Mesh3d(mesh_handle),
            MeshMaterial3d(main_mat_handle),
            skeleton_ref,
            Transform::default(),
            RenderLayers::layer(1),
        ))
        .set_parent_in_place(skeleton_entity);

    *spawned = true;
}

// ----------------------------------------------
// Startup system
// ----------------------------------------------

pub fn setup_assets_and_libraries(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    let model_handle: Handle<VoxelModelAsset> = asset_server.load("embedded://animatrwr/assets/agent.model");
    let anim_handle: Handle<VoxelAnimationAsset> = asset_server.load("embedded://animatrwr/assets/agent_walk.animation");

    let mut model_lib = ModelLibrary::default();
    model_lib.models.insert("soldier_female".to_string(), model_handle);

    commands.insert_resource(model_lib);
    commands.insert_resource(GlobalAnimationAsset(anim_handle));
}

pub fn setup_scene(mut commands: Commands) {
    // Camera
    commands.spawn((
        // Camera::default(),
        Camera3d::default(),
        Transform::from_xyz(10.0, 10.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        // maybe add `Frustum` if needed
    ));

    // Light
    commands.spawn((
        DirectionalLight {
            illuminance: 5000.0,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.5, 0.5, 0.0)),
    ));

    // commands.spawn(AmbientLight {
    //     color: Color::WHITE,
    //     brightness: 1.0,
    //     ..default()
    // });
}

pub fn debug_asset_loading(
    models: Res<ModelLibrary>,
    model_assets: Res<Assets<VoxelModelAsset>>,
    anim_assets: Res<Assets<VoxelAnimationAsset>>,
    anim_handle: Res<GlobalAnimationAsset>,
) {
    if let Some(model_handle) = models.models.get("soldier_female") {
        if let Some(asset) = model_assets.get(model_handle) {
            info!("Model loaded with {} points", asset.point_cloud.len());
        }
    }
    if let Some(anim) = anim_assets.get(&anim_handle.0) {
        info!("Animation loaded with {} clips", anim.clips.len());
    }
}

pub fn spawn_debug_cube(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh_handle = meshes.add(Cuboid::new(5.,5.,5.));
    let mat_handle = materials.add(StandardMaterial {
        base_color: Color::srgba(0.2, 0.7, 0.1, 0.5),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.spawn((
        Mesh3d(mesh_handle),
        MeshMaterial3d(mat_handle),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));
}

// pub fn check_material_pipeline(
//     pipeline_cache: Option<Res<PipelineCache>>,
//     materials: Res<Assets<SkinnedBillboardMaterial>>,
//     query: Query<&MeshMaterial3d<SkinnedBillboardMaterial>>,
// ) {
//     let pipeline_cache = match pipeline_cache {
//         Some(p) => p,
//         None => {
//             // info!("No pipeline cache yet...");
//             return;
//         },
//     };

//     for mat in query.iter() {
//         let handle = &mat.0;
//         if let Some(material) = materials.get(handle) {
//             // We can't directly get pipeline status from material, but we can check the pipeline cache
//             // This is a bit indirect; we'll just print that we're checking.
//             info!("Checking material pipeline for {:?}", handle);
//         }
//     }
// }

pub fn check_shader_loaded(
    asset_server: Res<AssetServer>,
    shaders: Res<Assets<Shader>>,
) {
    let shader_handle: Handle<Shader> = asset_server.load("shaders/skinned_billboard.wgsl");
    if let Some(shader) = shaders.get(&shader_handle) {
        info!("Shader loaded successfully");
    } else {
        info!("Shader not loaded yet or failed");
    }
}

// pub fn log_pipeline_errors(
//     pipeline_cache: Res<PipelineCache>,
//     materials: Res<Assets<SkinnedBillboardMaterial>>,
//     query: Query<&MeshMaterial3d<SkinnedBillboardMaterial>>,
// ) {
//     for mat_handle in query.iter() {
//         let handle = &mat_handle.0;
//         if let Some(handle) = materials.get(handle) {
//             if let Some(pipeline) = pipeline_cache.get_render_pipeline(handle) {
//                 info!("Pipeline ready for material");
//             } else {
//                 if let Some(error) = pipeline_cache.get_render_pipeline_error(handle) {
//                     error!("Pipeline error: {:?}", error);
//                 } else {
//                     info!("⏳ Pipeline still compiling...");
//                 }
//             }
//         }
//     }
// }


pub fn spawn_debug_quad(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    mut shaders: ResMut<Assets<ShaderBuffer>>,
) {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    let positions = vec![
        [-0.5, -0.5, 0.0],
        [0.5, -0.5, 0.0],
        [-0.5, 0.5, 0.0],
        [0.5, 0.5, 0.0],
    ];
    let point_indices = vec![0u32; 4];
    let indices = vec![0, 1, 2, 2, 1, 3];
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    let attr = MeshVertexAttribute::new("point_index", 4, VertexFormat::Uint32);
    mesh.insert_attribute(attr, point_indices);
    mesh.insert_indices(Indices::U32(indices));
    let mesh_handle = meshes.add(mesh);

    // Create a point cloud with a single point at (0,0,0)
    let point = GpuPointVertex {
        position: [0.0, 0.0, 0.0],
        normal: [0.0, 1.0, 0.0],
        color: [1.0, 0.0, 0.0, 1.0],
        bone_index: 0,
        _pad: 0,
    };
    let point_cloud = vec![point];
    let buffer_asset = ShaderBuffer::from(point_cloud);
    let buffer_handle = shaders.add(buffer_asset);
    let material = SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            point_size: 1.0,
            outline_mode: 0,
            ..default()
        },
        point_cloud: buffer_handle,
    };
    let mat_handle = materials.add(material);

    commands.spawn((
        Mesh3d(mesh_handle),
        MeshMaterial3d(mat_handle),
        Transform::from_xyz(0.0, 2.0, 0.0),
    ));
}


pub fn debug_mesh_visibility(
    query: Query<(&Mesh3d, &Transform, &Visibility)>,
) {
    for (mesh, transform, vis) in query.iter() {
        info!("Mesh visible: {:?}, transform: {:?}", vis, transform);
    }
}