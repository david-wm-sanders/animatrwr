//! Asset registration, deferred character spawning, pose evaluation and billboard rendering.
//! Viewer-specific input and presentation are registered by [`super::viewer::ViewerPlugin`].
mod animation;
mod bounds;
mod cache;
mod material;
mod mesh;
mod point_cloud;
mod spawn;

use crate::assets::*;
use crate::components::AnimationFinished;
pub(crate) use animation::sample_paused_pose;
use bevy::prelude::*;
pub(crate) use bounds::BoneBounds;
pub(crate) use cache::{VoxelCounts, VoxelGeometryCache};
pub use material::{SkinnedBillboardMaterial, SkinnedUniforms, VoxelRenderSettings};
pub use mesh::build_voxel_billboard_mesh;
pub(crate) use point_cloud::CharacterHollowing;
pub use point_cloud::VoxelHollowing;
pub use spawn::spawn_voxel_character;
pub(crate) use spawn::{spawn_voxel_character_with_playback, switch_geometry};

#[derive(Resource, Default)]
pub(crate) struct LoopMode(pub bool);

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

/// Installs voxel asset loaders, animation playback and skinned billboard rendering.
///
/// Add after Bevy's `DefaultPlugins`. Supply a single default-layer camera
/// or add [`super::viewer::ViewerPlugin`] for the interactive viewer.
pub struct VoxelAnimPlugin;

impl Plugin for VoxelAnimPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "skinned_billboard.wesl");
        app.init_asset::<VoxelModelAsset>()
            .init_asset::<VoxelAnimationAsset>()
            .init_asset::<RwrXmlAsset>()
            .init_asset_loader::<VoxelModelLoader>()
            .init_asset_loader::<VoxelAnimationLoader>()
            .init_asset_loader::<RwrXmlLoader>()
            .add_plugins(MaterialPlugin::<SkinnedBillboardMaterial>::default())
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
            .add_systems(
                Update,
                (
                    cache::invalidate_geometry,
                    switch_geometry,
                    spawn::prepare_pending_characters,
                )
                    .chain()
                    .in_set(VoxelAnimSet::Spawn),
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
