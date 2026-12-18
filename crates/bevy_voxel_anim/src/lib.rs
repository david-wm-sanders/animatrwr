//! Asset registration, deferred character spawning, pose evaluation and billboard rendering.
//!
//! Add [`VoxelAnimPlugin`] after Bevy's default plugins and use [`spawn_voxel_character`]
//! with handles to a model and an animation set. The plugin registers the asset
//! loaders if needed and embeds its shader. The host supplies the camera and input.
//! Import [`prelude`] for playback. Bundled assets need no installation discovery.
//! If using an external source, register it before Bevy's asset plugin.
//!
//! For simulation or tooling, choose [`VoxelPlaybackPlugin`] instead. Both setups
//! use the same spawn helpers, player controls, schedule sets and completion messages.
//! Queue characters in [`VoxelSpawnSet::Configure`] and observe completion after
//! [`VoxelAnimSet::Animate`]. With rendering, read billboard settings after [`VoxelAnimSet::UploadMaterials`].
//! World-space bounds update in `PostUpdate` after transform propagation.
//!
//! Each rendered character owns one row in a shared skin matrix buffer. Its render child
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
#[cfg(test)]
mod plugin_tests;
mod point_buffer;
mod point_pool;
mod poses;
mod render;
mod rotation;
mod strategy;
pub use render::status::{
    VoxelRenderStatus, VoxelSkinningWork, VoxelStatusPublished, VoxelViewReport,
};
#[cfg(feature = "experimental-multi-draw")]
pub use render::visibility::{VoxelVisibilityMasks, VoxelVisibilityProbe};
pub use strategy::{
    VoxelFallback, VoxelIndirectSupport, VoxelPath, VoxelPreferenceError, VoxelRenderIssue,
    VoxelRenderPreferences, VoxelRenderStrategy, VoxelSubmission,
};
mod schedule;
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
pub use schedule::{VoxelAnimSet, VoxelSpawnSet};
pub use snapshot::{BillboardCapture, VoxelDraws, VoxelSnapshot};
pub use spawn::{spawn_voxel_character, spawn_voxel_character_with_playback};

/// Common imports for spawning characters, controlling playback and observing completion.
/// Schedule input in [`VoxelAnimSet::Controls`] and read [`AnimationFinished`] after
/// [`VoxelAnimSet::Animate`]. Rendering and cache internals are available at the crate root.
pub mod prelude {
    pub use crate::{
        LoopMode, PoseSampler, RotationMethod, RotationSettings, TransportRange, VoxelAnimPlugin,
        VoxelAnimSet, VoxelPlaybackPlugin, VoxelRenderSettings, VoxelSpawnError, VoxelSpawnSet,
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

/// Installs voxel asset loaders, animation playback and skinned billboard rendering.
///
/// Add after Bevy's `DefaultPlugins`. Supply a default-layer camera for rendering.
/// Includes [`VoxelPlaybackPlugin`]. Install only one of the two public plugins.
pub struct VoxelAnimPlugin;

impl Plugin for VoxelAnimPlugin {
    fn build(&self, app: &mut App) {
        // Install rendering first so playback knows which preparation system owns the root.
        // RenderApp can be absent even when a host needs main-world draw data.
        app.add_plugins((VoxelRenderPlugin, VoxelPlaybackPlugin));
    }
}

/// Evaluates character poses and emits [`AnimationFinished`] without preparing draws.
///
/// Install after `MinimalPlugins` and `AssetPlugin`. An existing [`RwrAssetPlugin`]
/// is reused. Read [`components::SkeletonData`] after [`VoxelAnimSet::Animate`].
/// Use [`VoxelAnimPlugin`] instead for the viewer or offscreen rendering.
///
/// ```
/// use bevy::prelude::*;
/// use bevy_voxel_anim::VoxelPlaybackPlugin;
///
/// let mut app = App::new();
/// app.add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin));
/// app.update();
/// ```
pub struct VoxelPlaybackPlugin;

impl Plugin for VoxelPlaybackPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RwrAssetPlugin>() {
            app.add_plugins(RwrAssetPlugin);
        }
        app.init_resource::<RotationSettings>()
            .add_message::<AnimationFinished>();
        schedule::register_playback(app);
    }
}

struct VoxelRenderPlugin;

impl Plugin for VoxelRenderPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "skinned_billboard.wesl");
        #[cfg(feature = "experimental-compute-skinning")]
        bevy::asset::embedded_asset!(app, "skin_centres.wesl");
        #[cfg(feature = "experimental-multi-draw")]
        if app.world().contains_resource::<VoxelVisibilityProbe>()
            || app
                .world()
                .get_resource::<VoxelRenderPreferences>()
                .is_some_and(|r| r.gpu_visibility())
        {
            bevy::asset::embedded_asset!(app, "voxel_visibility.wesl");
        }
        #[cfg(feature = "experimental-multi-draw")]
        if app
            .world()
            .get_resource::<VoxelRenderPreferences>()
            .is_some_and(|r| r.gpu_visibility())
        {
            bevy::asset::embedded_asset!(app, "voxel_commands.wesl");
        }
        app.init_resource::<VoxelRenderPreferences>()
            .init_resource::<VoxelRenderStatus>();
        render::register(app);
        app.init_resource::<poses::PoseTable>()
            .init_resource::<VoxelRenderSettings>()
            .init_resource::<VoxelGeometryCache>();
        schedule::register_rendering(app);
    }
}
