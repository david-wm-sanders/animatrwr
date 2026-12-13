use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraState};
use bevy::camera_controller::pan_orbit_camera::controller::component::Sensitivity;
use bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::{Pickable, hover::PickingInteraction};
use bevy::mesh::{Indices, MeshVertexAttribute};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MeshMaterial3d};
use bevy::prelude::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::*;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

use crate::assets::*;
use crate::components::*;
use std::path::PathBuf;

const ATTRIBUTE_VOXEL_POINT_INDEX: MeshVertexAttribute =
    MeshVertexAttribute::new("Voxel_Point_Index", 8, VertexFormat::Uint32);
const ATTRIBUTE_VOXEL_QUAD_CORNER: MeshVertexAttribute =
    MeshVertexAttribute::new("Voxel_Quad_Corner", 9, VertexFormat::Float32x2);

// ----------------------------------------------
// Plugin and scheduling
// ----------------------------------------------

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelAnimSet {
    Controls,
    Spawn,
    Animate,
    UploadMaterials,
    DebugDraw,
}

#[derive(Component)]
struct FixedOrbitTarget(Option<Vec3>);

#[derive(Component)]
struct ViewerCamera;

pub struct VoxelAnimPlugin;

#[derive(Resource)]
struct FrameStats {
    average_delta: f32,
}

impl Default for FrameStats {
    fn default() -> Self {
        Self {
            average_delta: 1.0 / 60.0,
        }
    }
}

#[derive(Resource, Default)]
pub struct DiscoveredRwrFiles {
    pub models: Vec<PathBuf>,
    pub animations: Option<PathBuf>,
}

#[derive(Resource, Default)]
struct ExternalModelCatalog {
    models: Vec<(String, Handle<VoxelModelAsset>)>,
    animations: Option<Handle<VoxelAnimationAsset>>,
    pending_models: Vec<(String, Handle<RwrXmlAsset>)>,
    pending_animations: Option<Handle<RwrXmlAsset>>,
    active: usize,
    character: Option<Entity>,
    stress_characters: Vec<Entity>,
    stress_test: bool,
    stress_clip_name: String,
    started: bool,
    candidate_count: usize,
    failed_model_count: usize,
    wrong_type_model_count: usize,
}

#[derive(Component)]
pub struct DemoCharacter;

impl Plugin for VoxelAnimPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<VoxelModelAsset>()
            .init_asset::<VoxelAnimationAsset>()
            .init_asset::<RwrXmlAsset>()
            .init_asset_loader::<VoxelModelLoader>()
            .init_asset_loader::<VoxelAnimationLoader>()
            .init_asset_loader::<RwrXmlLoader>()
            .add_plugins(MaterialPlugin::<SkinnedBillboardMaterial>::default())
            .add_plugins(bevy::camera_controller::free_camera::FreeCameraPlugin)
            .init_resource::<AnimationViewer>()
            .init_resource::<FrameStats>()
            .add_message::<AnimationFinished>()
            .configure_sets(
                Update,
                (
                    VoxelAnimSet::Controls,
                    VoxelAnimSet::Spawn,
                    VoxelAnimSet::Animate,
                    VoxelAnimSet::UploadMaterials,
                    VoxelAnimSet::DebugDraw,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (stress_test_controls, search_picker, viewer_controls)
                    .chain()
                    .in_set(VoxelAnimSet::Controls),
            )
            .add_systems(Update, animate_skeletons.in_set(VoxelAnimSet::Animate))
            .add_systems(
                Update,
                update_skinned_materials.in_set(VoxelAnimSet::UploadMaterials),
            )
            .add_systems(Update, draw_stick_skeletons.in_set(VoxelAnimSet::DebugDraw));
        app.add_systems(Startup, (setup_viewer_hud, setup_search_picker))
            .add_systems(Update, update_frame_stats)
            .add_systems(Update, update_viewer_hud.after(update_frame_stats));
        app.init_resource::<ExternalModelCatalog>()
            .init_resource::<DiscoveredRwrFiles>()
            .add_systems(Startup, load_external_catalog)
            .add_systems(
                Update,
                finish_external_catalog
                    .in_set(VoxelAnimSet::Spawn)
                    .before(prepare_pending_characters),
            );
        app.add_systems(Update, initialize_orbit_target);
        app.add_systems(
            PreUpdate,
            pan_orbit_input.before(PanOrbitCamera::update_camera_positions),
        );
        app.add_systems(
            Update,
            prepare_pending_characters.in_set(VoxelAnimSet::Spawn),
        );
    }
}

/// Queue a character for spawning. The plugin waits for both assets, then creates its
/// skeleton and render passes. Call this for any number of characters and asset pairs.
pub fn spawn_voxel_character(
    commands: &mut Commands,
    model: Handle<VoxelModelAsset>,
    animations: Handle<VoxelAnimationAsset>,
    clip_name: impl Into<String>,
    transform: Transform,
) -> Entity {
    spawn_voxel_character_with_playback(
        commands, model, animations, clip_name, transform, 0.0, true, 1.0,
    )
}

fn spawn_voxel_character_with_playback(
    commands: &mut Commands,
    model: Handle<VoxelModelAsset>,
    animations: Handle<VoxelAnimationAsset>,
    clip_name: impl Into<String>,
    transform: Transform,
    time: f32,
    playing: bool,
    speed: f32,
) -> Entity {
    commands
        .spawn(PendingVoxelCharacter {
            model,
            animations,
            clip_name: clip_name.into(),
            transform,
            time,
            speed,
            playing,
        })
        .id()
}

// ----------------------------------------------
// Material & uniforms
// ----------------------------------------------

#[derive(Clone, ShaderType)]
pub struct SkinnedUniforms {
    pub bones: [Mat4; MAX_BONES],
    pub outline_color: Vec4,
    pub point_size: f32,
    pub outline_offset: f32,
    pub outline_mode: u32,
    pub bone_color_mode: u32,
    pub _pad: u32,
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
            bones: [Mat4::IDENTITY; MAX_BONES],
            outline_color: Vec4::new(0.05, 0.05, 0.05, 1.0),
            point_size: 1.4,
            outline_offset: 0.25,
            outline_mode: 0,
            bone_color_mode: 0,
            _pad: 0,
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinnedBillboardMaterial {
    #[uniform(0)]
    pub uniforms: SkinnedUniforms,
    #[storage(1, read_only)]
    pub points: Handle<ShaderBuffer>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VoxelGpuPoint {
    position: [f32; 4],
    packed_color: u32,
    bone_index: u32,
    _padding: [u32; 2],
}

fn build_voxel_point_buffer(points: &[VoxelPoint]) -> ShaderBuffer {
    let gpu_points: Vec<VoxelGpuPoint> = points
        .iter()
        .map(|point| {
            let color = [
                point.color.red,
                point.color.green,
                point.color.blue,
                point.color.alpha,
            ]
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u32);
            let position = point.position.to_array();
            VoxelGpuPoint {
                position: [position[0], position[1], position[2], 1.0],
                packed_color: color[0] | color[1] << 8 | color[2] << 16 | color[3] << 24,
                bone_index: point.bone_index,
                _padding: [0; 2],
            }
        })
        .collect();
    ShaderBuffer::from(gpu_points)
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
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            ATTRIBUTE_VOXEL_POINT_INDEX.at_shader_location(1),
            ATTRIBUTE_VOXEL_QUAD_CORNER.at_shader_location(2),
        ])?;
        descriptor.vertex.buffers = vec![vertex_layout];
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

pub fn build_voxel_billboard_mesh(points: &[VoxelPoint]) -> Mesh {
    let n = points.len();
    // Point indices and quad corners are explicit because vertex_index can
    // include a base-vertex offset when Bevy batches meshes into shared buffers.
    let positions = vec![[0.0_f32; 3]; n * 4];
    let mut point_indices = Vec::with_capacity(n * 4);
    let mut quad_corners = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    let corners = [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]];

    for i in 0..n {
        let base = (i * 4) as u32;
        point_indices.extend_from_slice(&[i as u32; 4]);
        quad_corners.extend_from_slice(&corners);
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(ATTRIBUTE_VOXEL_POINT_INDEX, point_indices);
    mesh.insert_attribute(ATTRIBUTE_VOXEL_QUAD_CORNER, quad_corners);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

// ----------------------------------------------
// Character creation and animation
// ----------------------------------------------

fn prepare_pending_characters(
    mut commands: Commands,
    pending: Query<(Entity, &PendingVoxelCharacter)>,
    models: Res<Assets<VoxelModelAsset>>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut point_buffers: ResMut<Assets<ShaderBuffer>>,
) {
    for (entity, pending) in &pending {
        let Some(model) = models.get(&pending.model) else {
            continue;
        };
        let Some(animation) = animations.get(&pending.animations) else {
            continue;
        };
        if !animation.name_to_index.contains_key(&pending.clip_name) {
            warn_once!("Animation clip '{}' was not found", pending.clip_name);
            continue;
        }
        if model.points.is_empty() {
            warn_once!("Cannot spawn a voxel character with an empty model");
            continue;
        }

        let mesh_handle = meshes.add(build_voxel_billboard_mesh(&model.points));
        let point_buffer = point_buffers.add(build_voxel_point_buffer(&model.points));
        let main_material = materials.add(SkinnedBillboardMaterial {
            uniforms: SkinnedUniforms::default(),
            points: point_buffer.clone(),
        });
        let outline_material = materials.add(SkinnedBillboardMaterial {
            uniforms: SkinnedUniforms {
                outline_mode: 1,
                ..default()
            },
            points: point_buffer,
        });

        commands.entity(entity).insert((
            SkeletonData::default(),
            VoxelModelRef(pending.model.clone()),
            AnimationSet(pending.animations.clone()),
            AnimationPlayer {
                clip_name: pending.clip_name.clone(),
                time: pending.time,
                playing: pending.playing,
                speed: pending.speed,
            },
            ClipTransition::default(),
            pending.transform,
            Visibility::default(),
        ));
        commands.entity(entity).remove::<PendingVoxelCharacter>();

        commands.spawn((
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(outline_material),
            SkinnedMeshInstance {
                skeleton: entity,
                model: pending.model.clone(),
            },
            Transform::default(),
            NoFrustumCulling,
            RenderLayers::layer(1),
            ChildOf(entity),
        ));
        commands.spawn((
            Mesh3d(mesh_handle),
            MeshMaterial3d(main_material),
            SkinnedMeshInstance {
                skeleton: entity,
                model: pending.model.clone(),
            },
            Transform::default(),
            NoFrustumCulling,
            RenderLayers::layer(0),
            ChildOf(entity),
        ));
    }
}

fn load_external_catalog(
    files: Res<DiscoveredRwrFiles>,
    asset_server: Res<AssetServer>,
    mut catalog: ResMut<ExternalModelCatalog>,
) {
    catalog.candidate_count = files.models.len();
    for path in &files.models {
        if let Some(path) = path.to_str() {
            debug!("Requesting external RWR model XML: {path}");
            catalog.pending_models.push((
                PathBuf::from(path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                asset_server.load(format!("rwr://{path}")),
            ));
        }
    }
    catalog.pending_animations = files.animations.as_ref().and_then(|path| {
        path.to_str().map(|path| {
            info!("Requesting external RWR animation XML: {path}");
            asset_server.load(format!("rwr://{path}"))
        })
    });
    info!(
        "Queued {} external model XML files",
        catalog.pending_models.len()
    );
}

fn finish_external_catalog(
    mut commands: Commands,
    mut catalog: ResMut<ExternalModelCatalog>,
    mut external_assets: ResMut<Assets<RwrXmlAsset>>,
    mut models: ResMut<Assets<VoxelModelAsset>>,
    mut animations: ResMut<Assets<VoxelAnimationAsset>>,
    fallback: Query<Entity, With<DemoCharacter>>,
    asset_server: Res<AssetServer>,
) {
    if catalog.started {
        return;
    }
    let mut waiting = false;
    let mut remaining_models = Vec::new();
    let pending_models = std::mem::take(&mut catalog.pending_models);
    for (name, handle) in pending_models {
        match external_assets.remove(handle.id()) {
            Some(RwrXmlAsset::Model(model)) => catalog.models.push((name, models.add(model))),
            Some(RwrXmlAsset::Animations(_)) => catalog.wrong_type_model_count += 1,
            None => {
                if matches!(
                    asset_server.get_load_state(handle.id()),
                    Some(bevy::asset::LoadState::Failed(_))
                ) {
                    let _ = name;
                    catalog.failed_model_count += 1;
                } else {
                    waiting = true;
                    remaining_models.push((name, handle));
                }
            }
        }
    }
    catalog.pending_models = remaining_models;
    if let Some(handle) = catalog.pending_animations.take() {
        match external_assets.remove(handle.id()) {
            Some(RwrXmlAsset::Animations(animation)) => {
                let clip_count = animation.clips.len();
                let frame_count = animation
                    .clips
                    .iter()
                    .map(|clip| clip.keyframes.len())
                    .sum::<usize>();
                let particle_counts = animation
                    .clips
                    .iter()
                    .flat_map(|clip| clip.keyframes.iter().map(|frame| frame.positions.len()))
                    .collect::<std::collections::BTreeSet<_>>();
                info!(
                    "Parsed external soldier animations ({clip_count} clips, {frame_count} frames, per-frame particle counts {particle_counts:?})"
                );
                catalog.animations = Some(animations.add(animation))
            }
            Some(RwrXmlAsset::Model(_)) => {
                warn!("RWR soldier_animations.xml contains a model root")
            }
            None => {
                if matches!(
                    asset_server.get_load_state(handle.id()),
                    Some(bevy::asset::LoadState::Failed(_))
                ) {
                    warn!("RWR soldier animation asset failed to load; keeping embedded fallback");
                    catalog.pending_animations = None;
                    catalog.started = true;
                    return;
                }
                waiting = true;
                catalog.pending_animations = Some(handle);
            }
        }
    } else if catalog.animations.is_none() {
        if catalog.pending_models.is_empty() {
            catalog.started = true;
            warn!("No RWR soldier animation file found; using embedded fallback");
            return;
        }
        waiting = true;
    }
    if waiting {
        return;
    }
    catalog.started = true;
    let Some(animation) = catalog.animations.clone() else {
        warn!("No usable RWR character model and animation pair found; keeping embedded fallback");
        return;
    };
    if catalog.models.is_empty() {
        info!(
            "RWR asset load summary: 0 models loaded, {} failed to parse/load, {} contained non-model XML",
            catalog.failed_model_count, catalog.wrong_type_model_count
        );
        if catalog.candidate_count == 0 {
            warn!(
                "RWR model scan returned no XML character models; see [discovery] scan output for paths and skip reasons"
            );
        } else {
            warn!(
                "All {} discovered RWR model candidates failed to load or parse; see preceding asset errors",
                catalog.candidate_count
            );
        }
        return;
    }
    let Some(animation_data) = animations.get(&animation) else {
        return;
    };
    let animation_particle_counts = animation_data
        .clips
        .iter()
        .flat_map(|clip| clip.keyframes.iter().map(|frame| frame.positions.len()))
        .collect::<std::collections::BTreeSet<_>>();
    let loaded_model_count = catalog.models.len();
    catalog.models.retain(|(_, handle)| {
        let model_particle_count = models.get(handle).map(|model| model.particle_count);
        model_particle_count.is_some_and(|count| animation_particle_counts.contains(&count))
    });
    info!(
        "RWR asset summary: {} models loaded, {} incompatible with animation particle counts {animation_particle_counts:?}, {} failed to parse/load, {} contained non-model XML",
        catalog.models.len(),
        loaded_model_count - catalog.models.len(),
        catalog.failed_model_count,
        catalog.wrong_type_model_count
    );
    let active_model = catalog
        .models
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case("soldier_agent_female"))
        .unwrap_or(0);
    let Some((_, model)) = catalog.models.get(active_model) else {
        warn!("No RWR models are compatible with soldier_animations.xml; using embedded fallback");
        return;
    };
    for entity in &fallback {
        commands.entity(entity).despawn();
    }
    let entity = spawn_voxel_character(
        &mut commands,
        model.clone(),
        animation,
        preferred_clip(animation_data),
        Transform::IDENTITY,
    );
    catalog.character = Some(entity);
    catalog.active = active_model;
    info!(
        "Loaded {} usable RWR character models; selected {}",
        catalog.models.len(),
        catalog.models[active_model].0,
    );
}

fn preferred_clip(animation: &VoxelAnimationAsset) -> String {
    if animation.name_to_index.contains_key("still") {
        return "still".to_owned();
    }
    animation
        .name_to_index
        .iter()
        .find_map(|(name, index)| {
            (name.parse::<usize>().is_err() && *index < animation.clips.len()).then(|| name.clone())
        })
        .unwrap_or_else(|| "0".to_owned())
}

fn animate_skeletons(
    time: Res<Time>,
    models: Res<Assets<VoxelModelAsset>>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut finished: MessageWriter<AnimationFinished>,
    mut query: Query<(
        Entity,
        &mut SkeletonData,
        &mut AnimationPlayer,
        &AnimationSet,
        &VoxelModelRef,
        &mut ClipTransition,
    )>,
) {
    for (entity, mut skeleton, mut player, animation_set, model_ref, mut transition) in &mut query {
        let Some(animation) = animations.get(&animation_set.0) else {
            continue;
        };
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        let Some(&clip_idx) = animation.name_to_index.get(&player.clip_name) else {
            continue;
        };
        let clip = &animation.clips[clip_idx];
        if clip.keyframes.is_empty() {
            continue;
        }

        let completed = {
            let player = &mut *player;
            advance_clip(
                &mut player.time,
                &mut player.playing,
                player.speed,
                clip,
                time.delta_secs(),
            )
        };
        if completed {
            finished.write(AnimationFinished {
                entity,
                clip_name: player.clip_name.clone(),
            });
        }

        let Some((frame0, frame1, fraction)) = sample_clip(clip, player.time) else {
            continue;
        };
        let blend = if let Some(outgoing) = transition.outgoing.as_mut() {
            outgoing.elapsed += time.delta_secs();
            if let Some(&old_idx) = animation.name_to_index.get(&outgoing.clip_name) {
                let old_clip = &animation.clips[old_idx];
                advance_clip(
                    &mut outgoing.time,
                    &mut outgoing.playing,
                    outgoing.speed,
                    old_clip,
                    time.delta_secs(),
                );
                if let Some((old0, old1, old_fraction)) = sample_clip(old_clip, outgoing.time) {
                    let amount = (outgoing.elapsed / outgoing.duration).clamp(0.0, 1.0);
                    update_bones_blended(
                        &mut skeleton,
                        (old0, old1, old_fraction),
                        (frame0, frame1, fraction),
                        amount,
                        model,
                    );
                    if amount >= 1.0 {
                        transition.outgoing = None;
                    }
                    continue;
                }
            }
            transition.outgoing = None;
            1.0
        } else {
            1.0
        };
        if blend >= 1.0 {
            update_bones_blended(
                &mut skeleton,
                (frame0, frame1, fraction),
                (frame0, frame1, fraction),
                1.0,
                model,
            );
        }
    }
}

fn advance_clip(
    time: &mut f32,
    playing: &mut bool,
    speed: f32,
    clip: &AnimationClip,
    delta: f32,
) -> bool {
    if !*playing {
        *time = time.clamp(0.0, clip.end_time.max(0.0));
        return false;
    }
    let step = delta * speed * clip.speed;
    if clip.looped && clip.end_time > 0.0 {
        *time = (*time + step).rem_euclid(clip.end_time);
        false
    } else if clip.end_time > 0.0 {
        let next = *time + step;
        let done = if step >= 0.0 {
            next >= clip.end_time
        } else {
            next <= 0.0
        };
        *time = next.clamp(0.0, clip.end_time);
        if done {
            *playing = false;
        }
        done
    } else {
        *time = (*time + step).max(0.0);
        false
    }
}

fn sample_clip(clip: &AnimationClip, time: f32) -> Option<(&Keyframe, &Keyframe, f32)> {
    let frames = &clip.keyframes;
    if frames.is_empty() {
        return None;
    }
    let after = frames.partition_point(|frame| frame.time <= time);
    Some(if frames.len() == 1 {
        (&frames[0], &frames[0], 0.0)
    } else if after == 0 {
        if clip.looped && clip.end_time > 0.0 {
            let last = frames.last()?;
            let first = &frames[0];
            let span = (clip.end_time - last.time + first.time).max(1e-6);
            let elapsed = clip.end_time - last.time + time;
            (last, first, (elapsed / span).clamp(0.0, 1.0))
        } else {
            (&frames[0], &frames[0], 0.0)
        }
    } else if after < frames.len() {
        let a = &frames[after - 1];
        let b = &frames[after];
        let span = (b.time - a.time).max(1e-6);
        (a, b, ((time - a.time) / span).clamp(0.0, 1.0))
    } else if clip.looped && clip.end_time > frames.last()?.time {
        let last = frames.last()?;
        let first = &frames[0];
        let span = (clip.end_time - last.time + first.time).max(1e-6);
        (last, first, ((time - last.time) / span).clamp(0.0, 1.0))
    } else {
        let last = frames.last()?;
        (last, last, 0.0)
    })
}

fn update_bones_blended(
    skeleton: &mut SkeletonData,
    outgoing: (&Keyframe, &Keyframe, f32),
    incoming: (&Keyframe, &Keyframe, f32),
    amount: f32,
    model: &VoxelModelAsset,
) {
    let (old0, old1, old_fraction) = outgoing;
    let (new0, new1, new_fraction) = incoming;
    if old0.positions.len() != model.particle_count
        || old1.positions.len() != model.particle_count
        || new0.positions.len() != model.particle_count
        || new1.positions.len() != model.particle_count
    {
        error_once!("Animation frame positions do not match the model particle count");
        return;
    }
    for (bone, &(a, b)) in model.stick_particle_indices.iter().enumerate() {
        let old_a = old0.positions[a].lerp(old1.positions[a], old_fraction);
        let old_b = old0.positions[b].lerp(old1.positions[b], old_fraction);
        let new_a = new0.positions[a].lerp(new1.positions[a], new_fraction);
        let new_b = new0.positions[b].lerp(new1.positions[b], new_fraction);
        let pos_a = old_a.lerp(new_a, amount);
        let pos_b = old_b.lerp(new_b, amount);
        let rest = model.bone_rest_dirs[bone];
        let direction = (pos_b - pos_a).try_normalize().unwrap_or(rest);
        let rest_axis = model.bone_rest_axes[bone];
        let animated_reference = model.bone_reference_indices[bone]
            .and_then(|reference| model.stick_particle_indices.get(reference))
            .map(|&(reference_a, reference_b)| {
                let old_reference_a =
                    old0.positions[reference_a].lerp(old1.positions[reference_a], old_fraction);
                let old_reference_b =
                    old0.positions[reference_b].lerp(old1.positions[reference_b], old_fraction);
                let new_reference_a =
                    new0.positions[reference_a].lerp(new1.positions[reference_a], new_fraction);
                let new_reference_b =
                    new0.positions[reference_b].lerp(new1.positions[reference_b], new_fraction);
                let old_reference = old_reference_b - old_reference_a;
                let new_reference = new_reference_b - new_reference_a;
                old_reference.lerp(new_reference, amount)
            });
        let animated_axis = animated_reference
            .map(|axis| project_axis(axis, direction))
            .filter(|axis| axis.length_squared() > 1e-6)
            .unwrap_or_else(|| {
                // Isolated/degenerate sticks keep a deterministic frame, including
                // when the animated direction is exactly opposite the rest axis.
                let fallback = if rest.dot(direction) < -0.9999 {
                    rest_axis
                } else {
                    Quat::from_rotation_arc(rest, direction) * rest_axis
                };
                let projected = project_axis(fallback, direction);
                if projected.length_squared() > 1e-6 {
                    projected
                } else {
                    stable_perpendicular(direction)
                }
            });
        let rotation = rotation_between_frames(rest, rest_axis, direction, animated_axis);
        skeleton.bone_matrices[bone] = Mat4::from_translation(pos_a) * Mat4::from_quat(rotation);
        skeleton.skin_matrices[bone] =
            skeleton.bone_matrices[bone] * model.inverse_bind_poses[bone];
    }
}

fn project_axis(axis: Vec3, direction: Vec3) -> Vec3 {
    (axis - direction * axis.dot(direction))
        .try_normalize()
        .unwrap_or(Vec3::ZERO)
}

fn stable_perpendicular(direction: Vec3) -> Vec3 {
    let reference =
        if direction.x.abs() <= direction.y.abs() && direction.x.abs() <= direction.z.abs() {
            Vec3::X
        } else if direction.y.abs() <= direction.z.abs() {
            Vec3::Y
        } else {
            Vec3::Z
        };
    project_axis(reference, direction)
}

fn rotation_between_frames(
    rest_direction: Vec3,
    rest_axis: Vec3,
    animated_direction: Vec3,
    animated_axis: Vec3,
) -> Quat {
    let rest_y = project_axis(rest_axis, rest_direction);
    let rest_z = rest_direction.cross(rest_y).normalize();
    let animated_y = project_axis(animated_axis, animated_direction);
    let animated_z = animated_direction.cross(animated_y).normalize();
    let rest_frame = Mat3::from_cols(rest_direction, rest_y, rest_z);
    let animated_frame = Mat3::from_cols(animated_direction, animated_y, animated_z);
    Quat::from_mat3(&(animated_frame * rest_frame.transpose()))
}

fn update_skinned_materials(
    viewer: Res<AnimationViewer>,
    mut materials: ResMut<Assets<SkinnedBillboardMaterial>>,
    skeletons: Query<&SkeletonData>,
    meshes: Query<(
        &SkinnedMeshInstance,
        &MeshMaterial3d<SkinnedBillboardMaterial>,
    )>,
) {
    for (instance, material_handle) in &meshes {
        let Ok(skeleton) = skeletons.get(instance.skeleton) else {
            continue;
        };
        let Some(mut material) = materials.get_mut(&material_handle.0) else {
            continue;
        };
        for i in 0..MAX_BONES {
            material.uniforms.bones[i] = if viewer.bypass_skinning {
                Mat4::IDENTITY
            } else {
                skeleton.skin_matrices[i]
            };
        }
        material.uniforms.bone_color_mode = viewer.bone_colors as u32;
    }
}

// ----------------------------------------------
// Viewer controls and skeleton gizmos
// ----------------------------------------------

fn viewer_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut viewer: ResMut<AnimationViewer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut characters: Query<(&AnimationSet, &mut AnimationPlayer, &mut ClipTransition)>,
    mut external: ResMut<ExternalModelCatalog>,
    mut commands: Commands,
) {
    if viewer.search_open {
        return;
    }
    if keys.just_pressed(KeyCode::KeyH) {
        viewer.show_ui = !viewer.show_ui;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        viewer.show_sticks = !viewer.show_sticks;
        info!("Stick visualization: {}", viewer.show_sticks);
    }
    if keys.just_pressed(KeyCode::KeyB) {
        viewer.bypass_skinning = !viewer.bypass_skinning;
        info!("Bind-pose render: {}", viewer.bypass_skinning);
    }
    if keys.just_pressed(KeyCode::KeyC) {
        viewer.bone_colors = !viewer.bone_colors;
    }
    if !external.stress_test && external.models.len() > 1 {
        let next_model = keys.just_pressed(KeyCode::KeyM);
        let previous_model = keys.just_pressed(KeyCode::KeyK);
        if next_model || previous_model {
            let model_count = external.models.len();
            let index = if previous_model {
                (external.active + model_count - 1) % model_count
            } else {
                (external.active + 1) % model_count
            };
            let selected_clip = external
                .character
                .and_then(|entity| characters.get(entity).ok())
                .map(|(_, player, _)| player.clip_name.clone());
            activate_external_model(
                &mut commands,
                &mut external,
                &animations,
                index,
                selected_clip.as_deref(),
            );
        }
    }
    for (set, mut player, mut transition) in &mut characters {
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        if keys.just_pressed(KeyCode::Space) {
            player.playing = !player.playing;
        }
        if keys.just_pressed(KeyCode::Comma) {
            player.time = (player.time - 1.0 / 30.0).max(0.0);
            player.playing = false;
        }
        if keys.just_pressed(KeyCode::Period) {
            let end = animation
                .name_to_index
                .get(&player.clip_name)
                .map(|&i| animation.clips[i].end_time)
                .unwrap_or(f32::MAX);
            player.time = (player.time + 1.0 / 30.0).min(end);
            player.playing = false;
        }
        let direction =
            if keys.just_pressed(KeyCode::KeyN) || keys.just_pressed(KeyCode::ArrowRight) {
                1
            } else if keys.just_pressed(KeyCode::KeyP) || keys.just_pressed(KeyCode::ArrowLeft) {
                -1
            } else {
                0
            };
        if direction != 0 {
            let current = animation
                .name_to_index
                .get(&player.clip_name)
                .copied()
                .unwrap_or(0);
            let count = animation.clips.len();
            if count > 0 {
                let next =
                    (current as isize + direction as isize).rem_euclid(count as isize) as usize;
                let name = animation
                    .name_to_index
                    .iter()
                    .find_map(|(name, &idx)| {
                        (idx == next && name.parse::<usize>().is_err()).then(|| name.clone())
                    })
                    .unwrap_or_else(|| next.to_string());
                player.play_clip(&mut transition, name, 0.2);
            }
        }
    }
}

#[derive(Component)]
struct ViewerHud;

#[derive(Component)]
struct SearchPanel;

#[derive(Component)]
struct SearchQueryLabel;

#[derive(Component)]
struct SearchResultsContainer;

#[derive(Component)]
struct SearchResultEntry(SearchChoice);

#[derive(Component)]
struct SearchResultContent;

#[derive(Clone)]
enum SearchChoice {
    Model(usize),
    Animation(String),
}

#[derive(Component)]
struct StressTestCharacter;

fn stress_test_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut viewer: ResMut<AnimationViewer>,
    mut external: ResMut<ExternalModelCatalog>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut commands: Commands,
    characters: Query<(Entity, &AnimationPlayer)>,
    mut cameras: Query<(Entity, &mut Transform, &mut Projection), With<ViewerCamera>>,
) {
    if !keys.just_pressed(KeyCode::KeyX) {
        return;
    }
    viewer.search_open = false;

    if !external.stress_test {
        let Some(animation_handle) = external.animations.clone() else {
            warn!("Stress test requires the external RWR model catalog");
            return;
        };
        let Some(animation) = animations.get(&animation_handle) else {
            warn!("Stress test animations are not ready");
            return;
        };
        if external.models.is_empty() {
            warn!("Stress test has no loaded RWR models");
            return;
        }

        let saved_player = external
            .character
            .and_then(|entity| characters.get(entity).ok())
            .map(|(_, player)| player.clone());
        let clip_name = saved_player
            .as_ref()
            .map(|player| player.clip_name.clone())
            .filter(|name| animation.name_to_index.contains_key(name))
            .unwrap_or_else(|| preferred_clip(animation));
        let time = saved_player.as_ref().map_or(0.0, |player| player.time);
        let playing = saved_player.as_ref().is_none_or(|player| player.playing);
        let speed = saved_player.as_ref().map_or(1.0, |player| player.speed);

        if let Some(entity) = external.character.take() {
            commands.entity(entity).despawn();
        }
        let columns = (external.models.len() as f32).sqrt().ceil() as usize;
        let rows = external.models.len().div_ceil(columns);
        let spacing = 65.0;
        let model_handles = external
            .models
            .iter()
            .map(|(_, handle)| handle.clone())
            .collect::<Vec<_>>();
        for (index, model) in model_handles.into_iter().enumerate() {
            let column = index % columns;
            let row = index / columns;
            let x = (column as f32 - (columns - 1) as f32 * 0.5) * spacing;
            let z = (row as f32 - (rows - 1) as f32 * 0.5) * spacing;
            let entity = spawn_voxel_character_with_playback(
                &mut commands,
                model,
                animation_handle.clone(),
                clip_name.clone(),
                Transform::from_xyz(x, 0.0, z),
                time,
                playing,
                speed,
            );
            commands.entity(entity).insert(StressTestCharacter);
            external.stress_characters.push(entity);
        }
        external.stress_clip_name = clip_name;
        external.stress_test = true;

        let columns_span = columns as f32 * spacing;
        let rows_span = rows as f32 * spacing;
        let half_span = columns_span.max(rows_span) * 0.5;
        let distance = (half_span * 3.5).max(180.0);
        let center = Vec3::new(0.0, 27.5, 0.0);
        let offset = Vec3::new(distance * 0.65, distance * 0.8, distance * 0.65);
        for (entity, mut transform, mut projection) in &mut cameras {
            transform.translation = center + offset;
            transform.look_at(center, Vec3::Y);
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.far = distance * 4.0;
            }
            commands
                .entity(entity)
                .remove::<PanOrbitCamera>()
                .remove::<FixedOrbitTarget>()
                .insert(FreeCamera {
                    walk_speed: 80.0,
                    run_speed: 240.0,
                    ..default()
                });
        }
        info!("Stress test enabled with {} models", external.models.len());
    } else {
        let player_state = external
            .stress_characters
            .iter()
            .find_map(|&entity| characters.get(entity).ok().map(|(_, player)| player.clone()));
        if let Some(player) = &player_state {
            external.stress_clip_name = player.clip_name.clone();
        }
        for entity in external.stress_characters.drain(..) {
            commands.entity(entity).despawn();
        }
        external.stress_test = false;

        if let (Some(animation_handle), Some((_, model_handle))) = (
            external.animations.clone(),
            external.models.get(external.active),
        ) {
            if let Some(animation) = animations.get(&animation_handle) {
                let player = player_state.unwrap_or(AnimationPlayer {
                    clip_name: external.stress_clip_name.clone(),
                    time: 0.0,
                    playing: true,
                    speed: 1.0,
                });
                let clip_name = if animation.name_to_index.contains_key(&player.clip_name) {
                    player.clip_name
                } else {
                    preferred_clip(animation)
                };
                external.character = Some(spawn_voxel_character_with_playback(
                    &mut commands,
                    model_handle.clone(),
                    animation_handle,
                    clip_name,
                    Transform::IDENTITY,
                    player.time,
                    player.playing,
                    player.speed,
                ));
            }
        }

        for (entity, mut transform, mut projection) in &mut cameras {
            transform.translation = Vec3::new(55.0, 38.0, 85.0);
            transform.look_at(Vec3::new(0.0, 28.0, 0.0), Vec3::Y);
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.far = 1000.0;
            }
            commands
                .entity(entity)
                .remove::<FreeCamera>()
                .remove::<FreeCameraState>()
                .insert((
                    pan_orbit_camera(),
                    FixedOrbitTarget(Some(Vec3::new(0.0, 28.0, 0.0))),
                ));
        }
        info!("Stress test disabled");
    }
}

fn pan_orbit_camera() -> PanOrbitCamera {
    let mut camera = PanOrbitCamera::default();
    camera.enabled_motion.pan = false;
    camera.sensitivity = Sensitivity {
        orbit: Vec2 { x: 1.0, y: 1.0 },
        zoom: 3.0,
    };
    camera
}

fn setup_search_picker(mut commands: Commands) {
    let panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(25),
                top: percent(8),
                width: percent(50),
                height: percent(84),
                padding: UiRect::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            },
            GlobalZIndex(100),
            BackgroundColor(Color::srgba(0.055, 0.065, 0.085, 0.98)),
            Visibility::Hidden,
            SearchPanel,
        ))
        .id();

    commands.entity(panel).with_children(|parent| {
        parent.spawn((
            Text::new("Find a model or animation"),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.96, 1.0)),
        ));
        parent.spawn((
            Node {
                width: percent(100),
                min_height: px(36),
                padding: UiRect::axes(px(10), px(7)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.14, 0.18)),
            Text::new("Type to search models and animations"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.86, 0.89, 0.94)),
            SearchQueryLabel,
        ));
        parent.spawn((
            Text::new("Click a result to select it | Esc to close"),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::srgb(0.62, 0.67, 0.75)),
        ));
        parent.spawn((
            Node {
                width: percent(100),
                flex_grow: 1.0,
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            SearchResultsContainer,
        ));
    });
}

fn search_picker(
    mut commands: Commands,
    mut keyboard: MessageReader<KeyboardInput>,
    mut viewer: ResMut<AnimationViewer>,
    mut external: ResMut<ExternalModelCatalog>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut characters: Query<(Entity, &AnimationSet, &mut AnimationPlayer, &mut ClipTransition)>,
    mut panels: Query<&mut Visibility, With<SearchPanel>>,
    mut query_text: Query<&mut Text, With<SearchQueryLabel>>,
    results_container: Query<Entity, With<SearchResultsContainer>>,
    result_rows: Query<Entity, With<SearchResultContent>>,
    clicked_rows: Query<(&PickingInteraction, &SearchResultEntry), Changed<PickingInteraction>>,
    mut row_backgrounds: Query<(&PickingInteraction, &mut BackgroundColor), With<SearchResultEntry>>,
    mut previous_results: Local<String>,
) {
    let keyboard_events = keyboard.read().cloned().collect::<Vec<_>>();
    for (interaction, mut color) in &mut row_backgrounds {
        color.0 = match interaction {
            PickingInteraction::Pressed => Color::srgb(0.22, 0.34, 0.48),
            PickingInteraction::Hovered => Color::srgb(0.16, 0.21, 0.29),
            PickingInteraction::None => Color::srgb(0.09, 0.11, 0.15),
        };
    }

    let mut selected = None;
    for (interaction, entry) in &clicked_rows {
        if *interaction == PickingInteraction::Pressed {
            selected = Some(entry.0.clone());
            break;
        }
    }

    if !viewer.search_open
        && !external.stress_test
        && keyboard_events
            .iter()
            .any(|event| event.state == ButtonState::Pressed && event.key_code == KeyCode::KeyF)
    {
        viewer.search_open = true;
        viewer.search_query.clear();
        previous_results.clear();
    } else if viewer.search_open {
        for event in &keyboard_events {
            if event.state != ButtonState::Pressed {
                continue;
            }
            match &event.logical_key {
                Key::Escape => viewer.search_open = false,
                Key::Backspace => {
                    viewer.search_query.pop();
                    previous_results.clear();
                }
                _ => {
                    if let Some(text) = &event.text
                        && !text.chars().any(char::is_control)
                    {
                        viewer.search_query.push_str(text);
                        previous_results.clear();
                    }
                }
            }
        }
    }

    if viewer.search_open && !external.stress_test && let Some(choice) = selected {
        let character = external
            .character
            .filter(|entity| characters.get(*entity).is_ok())
            .or_else(|| characters.iter().next().map(|(entity, ..)| entity));
        match choice {
            SearchChoice::Model(index) => {
                let selected_clip = character.and_then(|entity| {
                    characters
                        .get(entity)
                        .ok()
                        .map(|(_, _, player, _)| player.clip_name.clone())
                });
                activate_external_model(
                    &mut commands,
                    &mut external,
                    &animations,
                    index,
                    selected_clip.as_deref(),
                );
            }
            SearchChoice::Animation(name) => {
                if let Some(entity) = character
                    && let Ok((_, _, mut player, mut transition)) = characters.get_mut(entity)
                {
                    player.play_clip(&mut transition, name, 0.2);
                }
            }
        }
        viewer.search_open = false;
    }

    for mut visibility in &mut panels {
        *visibility = if viewer.search_open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for mut text in &mut query_text {
        let content = if viewer.search_query.is_empty() {
            "Type to search models and animations".to_owned()
        } else {
            format!("> {}", viewer.search_query)
        };
        if **text != content {
            **text = content;
        }
    }
    if !viewer.search_open {
        return;
    }

    let animation_handle = external
        .animations
        .clone()
        .or_else(|| characters.iter().next().map(|(_, set, ..)| set.0.clone()));
    let Some(animation) = animation_handle.as_ref().and_then(|handle| animations.get(handle)) else {
        return;
    };
    let query = viewer.search_query.to_lowercase();
    let mut matches = external
        .models
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| name.to_lowercase().contains(&query))
        .map(|(index, (name, _))| {
            (
                format!("MODEL  -  {name}"),
                SearchChoice::Model(index),
            )
        })
        .chain(
            animation
                .name_to_index
                .iter()
                .filter(|(name, index)| {
                    **index < animation.clips.len()
                        && name.parse::<usize>().is_err()
                        && name.to_lowercase().contains(&query)
                })
                .map(|(name, _)| {
                    (
                        format!("ANIMATION  -  {name}"),
                        SearchChoice::Animation(name.clone()),
                    )
                }),
        )
        .collect::<Vec<_>>();
    matches.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    matches.truncate(24);
    let signature = if matches.is_empty() {
        "<no-results>".to_owned()
    } else {
        matches
            .iter()
            .map(|(label, _)| label.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    if signature == *previous_results {
        return;
    }
    *previous_results = signature;

    for row in &result_rows {
        commands.entity(row).despawn();
    }
    let Some(container) = results_container.iter().next() else {
        return;
    };
    commands.entity(container).with_children(|parent| {
        if matches.is_empty() {
            parent.spawn((
                Text::new("No matching models or animations"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.73, 0.8)),
                SearchResultContent,
            ));
        }
        for (label, choice) in matches {
            parent
                .spawn((
                    Node {
                        width: percent(100),
                        min_width: percent(100),
                        height: px(30),
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(px(8)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.09, 0.11, 0.15)),
                    Pickable::default(),
                    SearchResultContent,
                    SearchResultEntry(choice),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.9, 0.92, 0.97)),
                        Pickable::IGNORE,
                    ));
                });
        }
    });
}

fn setup_viewer_hud(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            top: px(12),
            width: px(360),
            padding: UiRect::all(px(8)),
            ..default()
        },
        // BackgroundColor(Color::srgba(0.035, 0.045, 0.06, 0.88)),
        Text::new("Loading model and animation…"),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::srgb(0.9, 0.93, 0.97)),
        ViewerHud,
    ));
}

fn activate_external_model(
    commands: &mut Commands,
    external: &mut ExternalModelCatalog,
    animations: &Assets<VoxelAnimationAsset>,
    index: usize,
    selected_clip: Option<&str>,
) {
    if let Some(entity) = external.character.take() {
        commands.entity(entity).despawn();
    }
    external.active = index;
    let Some((_, model_handle)) = external.models.get(index) else {
        return;
    };
    let Some(animation_handle) = external.animations.clone() else {
        return;
    };
    let Some(animation) = animations.get(&animation_handle) else {
        return;
    };
    let clip_name = selected_clip
        .filter(|name| animation.name_to_index.contains_key(*name))
        .map(str::to_owned)
        .unwrap_or_else(|| preferred_clip(animation));
    external.character = Some(spawn_voxel_character(
        commands,
        model_handle.clone(),
        animation_handle,
        clip_name,
        Transform::IDENTITY,
    ));
}

fn update_viewer_hud(
    viewer: Res<AnimationViewer>,
    external: Res<ExternalModelCatalog>,
    frame_stats: Res<FrameStats>,
    asset_server: Res<AssetServer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    characters: Query<(&VoxelModelRef, &AnimationSet, &AnimationPlayer)>,
    mut hud: Query<(&mut Text, &mut Visibility), With<ViewerHud>>,
) {
    let content = characters
        .iter()
        .next()
        .map(|(model_ref, animation_set, player)| {
            let fps = 1.0 / frame_stats.average_delta.max(0.000_001);
            let frame_ms = frame_stats.average_delta * 1000.0;
            let external_model = external
                .character
                .and_then(|entity| characters.get(entity).ok())
                .and_then(|_| external.models.get(external.active));
            let model_line = if external.stress_test {
                format!("Model: LAB BENCH ({} models)", external.models.len())
            } else if let Some((name, _)) = external_model {
                format!(
                    "Model: [{}/{}] {}",
                    external.active + 1,
                    external.models.len(),
                    name
                )
            } else {
                let name = asset_server
                    .get_path(model_ref.0.id())
                    .and_then(|path| {
                        path.path()
                            .file_stem()
                            .and_then(|name| name.to_str())
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "Unknown model".to_owned());
                format!("Model: [1/1] {name}")
            };
            let animation = animations.get(&animation_set.0);
            let animation_position = animation
                .and_then(|asset| asset.name_to_index.get(&player.clip_name))
                .map(|&index| index + 1)
                .unwrap_or(0);
            let animation_total = animation.map_or(0, |asset| asset.clips.len());
            let camera_controls = if external.stress_test {
                "CAMERA:\nRMB: Look around\nM: Toggle mouse capture\nW/A/S/D: Move\nQ/E: Down/up\nShift: Move faster\nScroll: Change speed"
            } else {
                "CAMERA:\nRMB: Orbit\nA/D: Orbit left/right\nQ/E: Orbit up/down\nW/S: Zoom in/out"
            };
            let model_controls = if external.stress_test {
                "N/P: Previous/next clip\nSpace: Pause/resume\n,/.: Step one frame"
            } else {
                "F: Find model/animation\nK/M: Previous/next model\nN/P: Previous/next clip\nSpace: Pause/resume\n,/.: Step one frame"
            };
            let stress_controls = if external.stress_test {
                "X: Exit stress test\n"
            } else {
                "X: Stress test\n"
            };
            format!(
                "FPS: {fps:.1} ({frame_ms:.2} ms)\n{model_line}\nAnimation: [{animation_position}/{animation_total}] {}{}\n\n{camera_controls}\n\nANIMATION:\n{model_controls}\n\nOTHER:\n{stress_controls}G: Toggle skeleton\nB: Bypass skinning ({})\nC: Toggle model/bone colors ({})\nH: Hide UI",
                player.clip_name,
                if player.playing { "" } else { " (paused)" },
                if viewer.bypass_skinning { "ON" } else { "OFF" },
                if viewer.bone_colors { "bone" } else { "model" },
            )
        })
        .unwrap_or_else(|| {
            "VOXEL ANIMATOR\nLoading character…\n\nH  Hide this panel".to_owned()
        });

    for (mut text, mut visibility) in &mut hud {
        if **text != content {
            **text = content.clone();
        }
        *visibility = if viewer.show_ui {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn update_frame_stats(time: Res<Time>, mut frame_stats: ResMut<FrameStats>) {
    let delta = time.delta_secs();
    if delta.is_finite() && delta > 0.0 {
        frame_stats.average_delta += (delta - frame_stats.average_delta) * 0.08;
    }
}

fn draw_stick_skeletons(
    viewer: Res<AnimationViewer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<(
        &AnimationSet,
        &VoxelModelRef,
        &AnimationPlayer,
        &GlobalTransform,
    )>,
    mut gizmos: Gizmos,
) {
    if !viewer.show_sticks {
        return;
    }
    for (set, model_ref, player, transform) in &characters {
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        if viewer.bypass_skinning {
            for &(start, end) in &model.stick_particle_indices {
                let (Some(&from), Some(&to)) = (
                    model.rest_particle_positions.get(start),
                    model.rest_particle_positions.get(end),
                ) else {
                    continue;
                };
                gizmos.line(
                    transform.transform_point(from),
                    transform.transform_point(to),
                    Color::srgb(0.2, 0.9, 0.35),
                );
            }
            continue;
        }
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        let Some(&idx) = animation.name_to_index.get(&player.clip_name) else {
            continue;
        };
        let Some((a, b, amount)) = sample_clip(&animation.clips[idx], player.time) else {
            continue;
        };
        for &(start, end) in &model.stick_particle_indices {
            let (Some(a0), Some(a1), Some(b0), Some(b1)) = (
                a.positions.get(start),
                b.positions.get(start),
                a.positions.get(end),
                b.positions.get(end),
            ) else {
                continue;
            };
            let from = transform.transform_point(a0.lerp(*a1, amount));
            let to = transform.transform_point(b0.lerp(*b1, amount));
            gizmos.line(from, to, Color::srgb(0.2, 0.9, 0.35));
        }
    }
}

fn initialize_orbit_target(
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<&VoxelModelRef>,
    mut cameras: Query<&mut FixedOrbitTarget, With<PanOrbitCamera>>,
) {
    for mut target in &mut cameras {
        if target.0.is_some() {
            continue;
        }
        if let Some(center) = characters
            .iter()
            .filter_map(|model_ref| models.get(&model_ref.0))
            .map(|model| model.rest_pose_center)
            .next()
        {
            target.0 = Some(center);
        }
    }
}

/// Orbit around the fixed model center without picking. Right-drag and A/D/Q/E
/// orbit; W/S zoom toward or away from the same center.
fn pan_orbit_input(
    time: Res<Time>,
    viewer: Res<AnimationViewer>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mut cameras: Query<(&mut PanOrbitCamera, &GlobalTransform, &FixedOrbitTarget)>,
) {
    if viewer.search_open {
        for (mut controller, _, _) in &mut cameras {
            controller.end_move();
        }
        return;
    }
    let zoom_in = keys.pressed(KeyCode::KeyW);
    let zoom_out = keys.pressed(KeyCode::KeyS);
    let zoom_input = (zoom_in as i8 - zoom_out as i8) as f32 * 2.0;
    let orbit_left = keys.pressed(KeyCode::KeyA);
    let orbit_right = keys.pressed(KeyCode::KeyD);
    let orbit_up = keys.pressed(KeyCode::KeyQ);
    let orbit_down = keys.pressed(KeyCode::KeyE);
    let keyboard_orbit_active = orbit_left || orbit_right || orbit_up || orbit_down;
    let keyboard_orbit_input = Vec2::new(
        (orbit_right as i8 - orbit_left as i8) as f32,
        (orbit_up as i8 - orbit_down as i8) as f32,
    ) * (360.0 * time.delta_secs());

    for (mut controller, transform, target) in &mut cameras {
        let Some(target_world) = target.0 else {
            continue;
        };
        let anchor_view = transform
            .to_matrix()
            .inverse()
            .transform_point3(target_world)
            .as_dvec3();

        let orbit_active = buttons.pressed(MouseButton::Right) || keyboard_orbit_active;
        if buttons.just_pressed(MouseButton::Right)
            || (keyboard_orbit_active && !controller.current_motion.is_orbiting())
        {
            controller.start_orbit(Some(anchor_view));
        }
        if !buttons.pressed(MouseButton::Right)
            && !keyboard_orbit_active
            && (keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::KeyS))
        {
            controller.start_zoom(Some(anchor_view));
        }
        if orbit_active {
            let mouse_input = if buttons.pressed(MouseButton::Right) {
                mouse_motion.delta
            } else {
                Vec2::ZERO
            };
            controller.send_screenspace_input(mouse_input + keyboard_orbit_input);
        }
        if zoom_input != 0.0 {
            controller.send_zoom_input(zoom_input);
        }
        let orbit_key_released = keys.just_released(KeyCode::KeyA)
            || keys.just_released(KeyCode::KeyD)
            || keys.just_released(KeyCode::KeyQ)
            || keys.just_released(KeyCode::KeyE);
        if !orbit_active && (buttons.just_released(MouseButton::Right) || orbit_key_released) {
            if zoom_input != 0.0 {
                controller.start_zoom(Some(anchor_view));
                controller.send_zoom_input(zoom_input);
            } else {
                controller.end_move();
            }
        }
        if zoom_input == 0.0
            && !orbit_active
            && (keys.just_released(KeyCode::KeyW) || keys.just_released(KeyCode::KeyS))
        {
            controller.end_move();
        }
    }
}

pub fn setup_scene(mut commands: Commands, mut gizmo_configs: ResMut<GizmoConfigStore>) {
    // Draw skeleton lines over the opaque voxel model so the full structure stays visible.
    let (gizmo_config, _) = gizmo_configs.config_mut::<DefaultGizmoConfigGroup>();
    gizmo_config.render_layers = RenderLayers::layer(0);
    gizmo_config.depth_bias = -1.0;
    commands.insert_resource(ClearColor(Color::srgb(0.10, 0.10, 0.12)));
    let main_camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: 0,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            RenderLayers::layer(0),
            FixedOrbitTarget(None),
            ViewerCamera,
            Transform::from_xyz(55.0, 38.0, 85.0).looking_at(Vec3::new(0.0, 28.0, 0.0), Vec3::Y),
            pan_orbit_camera(),
        ))
        .id();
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
