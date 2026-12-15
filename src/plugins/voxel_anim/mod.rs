//! Asset registration, deferred character spawning, pose evaluation and billboard rendering.
//! Viewer-specific input and presentation are registered by [`super::viewer::ViewerPlugin`].
mod animation;
mod bounds;
mod cache;
pub mod components;
mod material;
mod mesh;
mod point_cloud;
mod snapshot;
mod spawn;

pub use animation::sample_paused_pose;
use bevy::prelude::*;
use bevy_rwr_assets::RwrAssetPlugin;
pub use bounds::BoneBounds;
pub use cache::{VoxelCounts, VoxelGeometryCache};
use components::AnimationFinished;
pub use material::{SkinnedBillboardMaterial, SkinnedUniforms, VoxelRenderSettings};
pub use mesh::build_voxel_billboard_mesh;
pub use point_cloud::{CharacterHollowing, VoxelHollowing};
pub use snapshot::{VoxelDraws, VoxelSnapshot};
pub use spawn::{spawn_voxel_character, spawn_voxel_character_with_playback};

/// Optional global override. Enabling it restarts completed one-shot clips.
#[derive(Resource, Default)]
pub struct LoopMode(pub bool);

/// Ordered phases in Bevy's `Update` schedule. Controls and debug drawing are extension points.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelAnimSet {
    /// Apply input and select characters before spawning.
    Controls,
    /// Resolve pending assets and create skeletons and render children.
    Spawn,
    /// Advance players and compute bone transforms.
    Animate,
    /// Copy skinning matrices and display settings to both render passes.
    UploadMaterials,
    /// Draw overlays using the evaluated pose.
    DebugDraw,
}

/// Ordered extension points nested inside [VoxelAnimSet::Spawn].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelSpawnSet {
    /// Queue characters and apply per-character settings before geometry work.
    Configure,
    /// Evict stale geometry and replace changed variants on existing characters.
    Geometry,
    /// Resolve pending characters before animation in the same update.
    Prepare,
}

/// Installs voxel asset loaders, animation playback and skinned billboard rendering.
///
/// Add after Bevy's `DefaultPlugins`. Supply a single default-layer camera
/// or add [`super::viewer::ViewerPlugin`] for the interactive viewer.
pub struct VoxelAnimPlugin;

impl Plugin for VoxelAnimPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "skinned_billboard.wesl");
        if !app.is_plugin_added::<RwrAssetPlugin>() {
            app.add_plugins(RwrAssetPlugin);
        }
        app.add_plugins(MaterialPlugin::<SkinnedBillboardMaterial>::default())
            .init_resource::<VoxelRenderSettings>()
            .init_resource::<VoxelGeometryCache>()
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
            .configure_sets(
                Update,
                (
                    VoxelSpawnSet::Configure,
                    VoxelSpawnSet::Geometry,
                    VoxelSpawnSet::Prepare,
                )
                    .chain()
                    .in_set(VoxelAnimSet::Spawn),
            )
            .add_systems(
                Update,
                (cache::invalidate_geometry, spawn::switch_geometry)
                    .chain()
                    .in_set(VoxelSpawnSet::Geometry),
            )
            .add_systems(
                Update,
                spawn::prepare_pending_characters.in_set(VoxelSpawnSet::Prepare),
            )
            .add_systems(
                Update,
                animation::animate_skeletons.in_set(VoxelAnimSet::Animate),
            )
            .add_systems(
                Update,
                material::update_skinned_materials.in_set(VoxelAnimSet::UploadMaterials),
            )
            .add_systems(
                PostUpdate,
                bounds::update_bounds
                    .after(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            );
    }
}
