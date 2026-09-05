use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::camera::visibility::RenderLayers;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MeshMaterial3d};
use bevy::asset::RenderAssetUsages;
use bevy::shader::ShaderRef;
use std::collections::HashMap;
use crate::assets::*;
use crate::components::*;
use crate::resources::*;

// ----------------------------------------------
// Uniforms
// ----------------------------------------------

#[derive(Clone, ShaderType)]
struct SkinnedUniforms {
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
            point_size: 0.05,
            outline_color: Vec4::new(0.0, 0.0, 0.0, 1.0),
            outline_offset: 0.01,
            outline_mode: 0,
            _pad: Vec3::ZERO,
        }
    }
}

// ----------------------------------------------
// Material with manual AsBindGroup
// ----------------------------------------------

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinnedBillboardMaterial {
    pub uniforms: SkinnedUniforms,
    pub point_cloud: Vec<GpuPointVertex>,
}

// impl AsBindGroup for SkinnedBillboardMaterial {
//     type Data = ();

//     fn bind_group_layout(&self, layout: &mut RenderLayout) -> Result<(), AsBindGroupError> {
//         // Add uniform binding at group 2, binding 100
//         layout.add_binding(
//             2,
//             &BindGroupLayoutEntry {
//                 binding: 100,
//                 visibility: ShaderVisibility::All,
//                 ty: BindingType::Buffer {
//                     ty: BufferBindingType::Uniform,
//                     has_dynamic_offset: false,
//                     min_binding_size: None,
//                 },
//                 count: None,
//             },
//         );
//         // Add storage binding at group 2, binding 101
//         layout.add_binding(
//             2,
//             &BindGroupLayoutEntry {
//                 binding: 101,
//                 visibility: ShaderVisibility::All,
//                 ty: BindingType::Buffer {
//                     ty: BufferBindingType::Storage { read_only: true },
//                     has_dynamic_offset: false,
//                     min_binding_size: None,
//                 },
//                 count: None,
//             },
//         );
//         Ok(())
//     }

//     fn bind_group(
//         &self,
//         layout: &RenderLayout,
//         render_device: &RenderDevice,
//         render_queue: &RenderQueue,
//     ) -> Result<BindGroup, AsBindGroupError> {
//         // Uniform buffer
//         let uniform_buffer = render_device.create_buffer(&BufferDescriptor {
//             label: Some("skinned_uniforms"),
//             size: std::mem::size_of::<SkinnedUniforms>() as u64,
//             usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
//             mapped_at_creation: false,
//         });
//         render_queue.write_buffer(&uniform_buffer, 0, bytemuck::cast_slice(&[self.uniforms]));

//         // Storage buffer for point cloud
//         let storage_buffer = render_device.create_buffer(&BufferDescriptor {
//             label: Some("point_cloud_storage"),
//             size: (self.point_cloud.len() * std::mem::size_of::<GpuPointVertex>()) as u64,
//             usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
//             mapped_at_creation: false,
//         });
//         render_queue.write_buffer(&storage_buffer, 0, bytemuck::cast_slice(&self.point_cloud));

//         // Bind group entries
//         let entries = [
//             BindGroupEntry {
//                 binding: 100,
//                 resource: BindingResource::Buffer(BufferBinding {
//                     buffer: &uniform_buffer,
//                     offset: 0,
//                     size: None,
//                 }),
//             },
//             BindGroupEntry {
//                 binding: 101,
//                 resource: BindingResource::Buffer(BufferBinding {
//                     buffer: &storage_buffer,
//                     offset: 0,
//                     size: None,
//                 }),
//             },
//         ];

//         let bind_group = render_device.create_bind_group(&BindGroupDescriptor {
//             label: Some("skinned_billboard_bind_group"),
//             layout: &layout.bind_group_layouts[2],
//             entries: &entries,
//         });

//         Ok(bind_group)
//     }
// }

impl Material for SkinnedBillboardMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/skinned_billboard.wgsl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/skinned_billboard.wgsl".into()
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
        None => return,
    };

    for (mut skeleton_data, mut anim_player, instance) in query.iter_mut() {
        if !anim_player.playing {
            continue;
        }

        let model_handle = models.models.get(&instance.model_name)
            .expect("Model not found in library");
        let model_asset = model_assets.get(model_handle)
            .expect("Model asset not loaded");

        let clip_idx = anim_asset.name_to_index.get(&anim_player.clip_name)
            .expect("Clip name not found in animation asset");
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

        let mut i = 0;
        while i < keyframes.len() - 1 && keyframes[i + 1].time < anim_player.time {
            i += 1;
        }
        let next = i + 1;
        if next >= keyframes.len() {
            update_skeleton_from_frame(&mut skeleton_data, keyframes.last().unwrap(), model_asset);
            continue;
        }

        let t0 = keyframes[i].time;
        let t1 = keyframes[next].time;
        let frac = ((anim_player.time - t0) / (t1 - t0)).clamp(0.0, 1.0);

        let frame0 = &keyframes[i];
        let frame1 = &keyframes[next];

        let mut current_positions = HashMap::new();
        for (id, pos0) in frame0.positions.iter() {
            if let Some(pos1) = frame1.positions.get(id) {
                let interp = pos0.lerp(*pos1, frac);
                current_positions.insert(*id, interp);
            } else {
                current_positions.insert(*id, *pos0);
            }
        }
        for (id, pos1) in frame1.positions.iter() {
            if !current_positions.contains_key(id) {
                current_positions.insert(*id, *pos1);
            }
        }

        for (bone_idx, stick) in model_asset.sticks.iter().enumerate() {
            if bone_idx >= 17 { break; }
            if let Some(parent_pos) = current_positions.get(&stick.a) {
                skeleton_data.bone_matrices[bone_idx] = Mat4::from_translation(*parent_pos);
            }
        }
    }
}

fn update_skeleton_from_frame(skeleton_data: &mut SkeletonData, frame: &Keyframe, model: &VoxelModelAsset) {
    for (bone_idx, stick) in model.sticks.iter().enumerate() {
        if bone_idx >= 17 { break; }
        if let Some(pos) = frame.positions.get(&stick.a) {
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

pub fn spawn_instances_if_ready(
    mut commands: Commands,
    models: Res<ModelLibrary>,
    model_assets: Res<Assets<VoxelModelAsset>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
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

    // Main material
    let main_material = SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            point_size: 0.05,
            outline_mode: 0,
            ..default()
        },
        point_cloud: point_cloud.clone(),
    };
    let main_mat_handle = materials.add(main_material);

    // Outline material
    let outline_material = SkinnedBillboardMaterial {
        uniforms: SkinnedUniforms {
            point_size: 0.07,
            outline_color: Vec4::new(0.0, 0.0, 0.0, 1.0),
            outline_offset: 0.02,
            outline_mode: 1,
            ..default()
        },
        point_cloud: point_cloud.clone(),
    };
    let outline_mat_handle = materials.add(outline_material);

    // Dummy mesh
    let mut dummy = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    dummy.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 6]);
    let mesh_handle = meshes.add(dummy);

    // Skeleton parent
    let skeleton_entity = commands
        .spawn((
            SkeletonData::default(),
            AnimationPlayer {
                clip_name: "walk".to_string(),
                time: 0.0,
                playing: true,
                speed: 1.0,
            },
            ModelInstance {
                model_name: "soldier_female".to_string(),
            },
            Transform::default(),
        ))
        .id();

    let skeleton_ref = SkeletonRef(skeleton_entity);

    // Outline child
    let _outline_entity = commands
        .spawn((
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(outline_mat_handle),
            skeleton_ref.clone(),
            Transform::default(),
            RenderLayers::layer(0),
        ))
        .set_parent_in_place(skeleton_entity)
        .id();

    // Main child
    let _main_entity = commands
        .spawn((
            Mesh3d(mesh_handle),
            MeshMaterial3d(main_mat_handle),
            skeleton_ref,
            Transform::default(),
            RenderLayers::layer(1),
        ))
        .set_parent_in_place(skeleton_entity)
        .id();

    *spawned = true;
}

// ----------------------------------------------
// Startup system
// ----------------------------------------------

pub fn setup_assets_and_libraries(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    let model_handle: Handle<VoxelModelAsset> = asset_server.load("embedded://agent.model");
    let anim_handle: Handle<VoxelAnimationAsset> = asset_server.load("embedded://agent_walk.animation");

    let mut model_lib = ModelLibrary::default();
    model_lib.models.insert("soldier_female".to_string(), model_handle);

    commands.insert_resource(model_lib);
    commands.insert_resource(GlobalAnimationAsset(anim_handle));
}

pub fn setup_scene(mut commands: Commands) {
    // Camera
    commands.spawn((
        Camera3d::default(),
        Camera {
            // optional settings
            ..default()
        },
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
}