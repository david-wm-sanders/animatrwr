//! Asset registration, deferred character spawning, pose evaluation and billboard rendering.
//!
//! Add [`VoxelAnimPlugin`] after Bevy's default plugins and use [`spawn_voxel_character`]
//! with handles to a model and an animation set. The plugin registers the asset
//! loaders if needed and embeds its shader. The host supplies the camera and input.
//! Import [`prelude`] for playback. Bundled assets need no installation discovery.
//! If using an external source, register it before Bevy's asset plugin.
//!
//! Queue characters in [`VoxelSpawnSet::Configure`] and observe completion after
//! [`VoxelAnimSet::Animate`]. Read the billboard settings after [`VoxelAnimSet::UploadMaterials`].
//! World-space bounds update in `PostUpdate` after transform propagation.
//!
//! Each character owns one row in a shared skin matrix buffer. Its render child
//! reserves its `MeshTag` for that row. Read the evaluated matrices from
//! [`components::SkeletonData`] on the character root. Each model has a
//! leased range of immutable points. All characters and cameras use one shared index buffer per
//! render device. Billboards write depth in the main pass and skip Bevy's
//! prepass and shadow maps, even when the host enables them.
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

mod animation;
mod appearance;
mod bounds;
mod cache;
pub mod components;
mod error;
mod point_buffer;
mod point_pool;
mod poses;
mod render;
mod rotation;
mod snapshot;
mod spawn;

pub use animation::sample_paused_pose;
pub use appearance::{BoneColorOverride, SkinnedUniforms, VoxelRenderSettings};
use bevy::prelude::*;
use bevy_rwr_assets::RwrAssetPlugin;
pub use bevy_rwr_assets::{VoxelPoint, VoxelPosition, VoxelPositionError};
pub use bounds::BoneBounds;
pub use cache::{VoxelCount, VoxelGeometryCache};
use components::AnimationFinished;
pub use error::{
    AllocationError, BillboardError, BoundsError, SnapshotError, TransportRangeError,
    VoxelSpawnError,
};
pub use point_pool::PointAllocation;
pub use render::{BillboardBuffers, BillboardDraw, VoxelBindGroups};
pub use rotation::{PoseSampler, RotationMethod, RotationSettings, TransportRange};
pub use snapshot::{BillboardCapture, VoxelDraws, VoxelSnapshot};
pub use spawn::{spawn_voxel_character, spawn_voxel_character_with_playback};

/// Common imports for spawning characters, controlling playback and observing completion.
/// Schedule input in [`VoxelAnimSet::Controls`] and read [`AnimationFinished`] after
/// [`VoxelAnimSet::Animate`]. Rendering and cache internals are available at the crate root.
pub mod prelude {
    pub use crate::{
        LoopMode, PoseSampler, RotationMethod, RotationSettings, TransportRange, VoxelAnimPlugin,
        VoxelAnimSet, VoxelRenderSettings, VoxelSpawnError, VoxelSpawnSet,
        components::{
            AnimationFinished, AnimationPlayer, AnimationSet, ClipTransition,
            PendingVoxelCharacter, SkeletonData, VoxelModelRef, VoxelSpawnFailed,
        },
        spawn_voxel_character, spawn_voxel_character_with_playback,
    };
    pub use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset, VoxelPoint, VoxelPosition};
}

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
    /// Update the shared pose table and bone colours.
    /// The original set name preserves scheduling for existing hosts.
    UploadMaterials,
    /// Draw overlays using the evaluated pose.
    DebugDraw,
}

/// Ordered extension points nested inside [`VoxelAnimSet::Spawn`].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelSpawnSet {
    /// Queue characters and apply per-character settings before geometry work.
    Configure,
    /// Evict stale geometry before preparing new characters.
    Geometry,
    /// Resolve pending characters before animation in the same update.
    Prepare,
}

/// Installs voxel asset loaders, animation playback and skinned billboard rendering.
///
/// Add after Bevy's `DefaultPlugins`. Supply a default-layer camera for rendering.
pub struct VoxelAnimPlugin;

impl Plugin for VoxelAnimPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "skinned_billboard.wesl");
        #[cfg(feature = "experimental-compute-skinning")]
        bevy::asset::embedded_asset!(app, "skin_centres.wesl");
        if !app.is_plugin_added::<RwrAssetPlugin>() {
            app.add_plugins(RwrAssetPlugin);
        }
        render::register(app);
        app.init_resource::<poses::PoseTable>()
            .init_resource::<VoxelRenderSettings>()
            .init_resource::<RotationSettings>()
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
                cache::invalidate_geometry.in_set(VoxelSpawnSet::Geometry),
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
                (poses::upload, appearance::update_bone_colors)
                    .in_set(VoxelAnimSet::UploadMaterials),
            )
            .add_systems(
                PostUpdate,
                bounds::update_bounds
                    .after(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            );
    }
}
