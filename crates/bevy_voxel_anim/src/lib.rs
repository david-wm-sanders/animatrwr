//! Load and animate RWR characters. The renderer owns the shared GPU resources.
//!
//! The adapter specialises [`RwrLayout`] for 17 matrices. Existing hosts can keep
//! importing render preferences, status, draw types and capture helpers here.
//! For procedural point clouds without RWR playback, use [`bevy_animated_pointclouds`]
//! directly.
//!
//! # Choose one plugin
//!
//! - For simulation or tooling, add [`VoxelPlaybackPlugin`] after `MinimalPlugins` and `AssetPlugin`.
//!   Run the bundled example with `cargo run -p bevy_voxel_anim --example playback`.
//! - For rendering, add [`VoxelAnimPlugin`] after `DefaultPlugins`. It includes playback
//!   and installs or reuses the renderer that embeds the shaders. The host supplies the camera and input.
//!
//! Both register or reuse [`RwrAssetPlugin`]. Register external asset sources before
//! `AssetPlugin`. Bundled assets need no installation discovery.
//!
//! # Host API
//!
//! Import [`prelude`] for common playback tasks. Use the public [`VoxelAnimSet`] and
//! [`VoxelSpawnSet`] sets in `Update` to order host systems. The systems inside them are private.
//!
//! | Task | Entry points |
//! | --- | --- |
//! | Queue a character | Call [`spawn_voxel_character`] or [`spawn_voxel_character_with_playback`] in [`VoxelSpawnSet::Configure`]. The returned root starts with [`components::PendingVoxelCharacter`]. |
//! | Handle failure | Query `Added<VoxelSpawnFailed>` for a terminal [`components::VoxelSpawnFailed`]. Inspect its [`VoxelSpawnError`]. The host owns cleanup. |
//! | Control playback | After [`VoxelSpawnSet::Prepare`] and before [`VoxelAnimSet::Animate`], edit [`components::AnimationPlayer`] or switch clips with [`components::ClipTransition`]. [`RotationSettings`] and optional [`LoopMode`] apply globally. |
//! | Observe a pose | After [`VoxelAnimSet::Animate`], query [`components::SkeletonData`] and read the buffered [`components::AnimationFinished`] message. See its consumer example. Use [`PoseSampler`] for independent sampling. |
//! | Choose playback execution | Insert [`VoxelPlaybackExecution`] before either plugin. Inspect [`VoxelPlaybackStatus`] after registration. Playback defaults to serial. |
//! | Request a fresh pose | Keep [`PoseEvaluationPolicy::Always`] (the default) for off-camera consumers. Visibility policies can defer joint and matrix updates independently of playback. |
//! | Configure a view | Supply [`VoxelRenderPreferences`] before installing the renderer. See [`VoxelStandardCamera`], [`VoxelRasterCamera`] and [`VoxelCameraFade`] for camera options. |
//! | Inspect a draw | Read [`SkinnedUniforms`] after [`VoxelAnimSet::UploadMaterials`]. World bounds update after transform propagation in `PostUpdate`. [`VoxelDraws::snapshot`] returns a [`VoxelSnapshot`] or [`SnapshotError`]. |
//! | Check rendering | [`VoxelRenderStatus`] reports the previous render frame. Order extraction readers after [`VoxelStatusPublished`]. [`diagnostics`] includes live counts. The `visibility-probe` feature adds offline instrumentation. |
//!
//! # Opt into parallel playback
//!
//! Enable the crate feature `parallel-playback` for hosts with many moving characters.
//! The host owns Bevy's compute pool. Install the host plugins first, then request
//! playback once before adding either voxel plugin.
//!
//! ```
//! use bevy::prelude::*;
//! use bevy_voxel_anim::prelude::*;
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, AssetPlugin::default()))
//!     .insert_resource(VoxelPlaybackExecution::Parallel)
//!     .add_plugins(VoxelPlaybackPlugin);
//! let status = app.world().resource::<VoxelPlaybackStatus>();
//! assert_eq!(status.requested, VoxelPlaybackExecution::Parallel);
//! if status.fallback.is_some() {
//!     assert_eq!(status.effective, VoxelPlaybackExecution::Serial);
//! }
//! ```
//!
//! For a rendered host use `DefaultPlugins` and [`VoxelAnimPlugin`] in the same order.
//! A missing feature, unsupported target or fewer than two available workers leaves
//! playback serial. Changing the request after registration has no effect. Character
//! visibility policy is independent of this choice. Read completed poses and ordered
//! messages after [`VoxelAnimSet::Animate`] in either mode.
//!
//! # Renderer ownership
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
mod execution;
#[cfg(test)]
mod plugin_tests;
mod point_buffer;
mod point_pool;
mod poses;
mod proximity;
// Compile the private renderer probes alongside the RWR fixtures in unit tests.
#[cfg(test)]
#[path = "../../bevy_animated_pointclouds/src/render/mod.rs"]
mod render;
#[cfg(not(test))]
use bevy_animated_pointclouds as render;
#[cfg(test)]
use bevy_animated_pointclouds::{CameraCapsule, PrewarmVoxelCameraFade, VoxelPoint8};
mod rotation;
mod strategy;
pub use bevy_animated_pointclouds::{
    VoxelRasterBudget, VoxelRasterCamera, VoxelRasterIssue, VoxelRasterReport, VoxelSelectionGlow,
    VoxelSkinningWork, VoxelStandardCamera, VoxelStatusPublished, VoxelViewReport,
};
#[cfg(feature = "static-cloud")]
#[doc(hidden)]
pub use render::static_cloud;
pub use render::{VoxelRenderStatus, VoxelVisibilityMasks, VoxelVisibilityProbe, diagnostics};
pub use strategy::{
    VoxelFallback, VoxelIndirectSupport, VoxelPath, VoxelPreferenceError, VoxelRenderIssue,
    VoxelRenderPreferences, VoxelRenderStrategy, VoxelSubmission,
};
mod schedule;
mod snapshot;
mod spawn;

pub use animation::sample_paused_pose;
pub use appearance::{
    BoneColorOverride, SkinnedUniforms, VoxelOutlineSettings, VoxelRenderSettings,
};
use bevy::prelude::*;
use bevy_rwr_assets::RwrAssetPlugin;
pub use bevy_rwr_assets::{VoxelPoint, VoxelPosition, VoxelPositionError};
pub use bounds::BoneBounds;
pub use cache::{VoxelCount, VoxelGeometryCache};
use components::AnimationFinished;
pub use components::{PoseEvaluationPolicy, SurfaceFade, VoxelCameraFade, VoxelSurfaceOpacity};
pub use error::{
    AllocationError, BillboardError, BoundsError, SnapshotError, TransportRangeError,
    VoxelSpawnError,
};
pub use execution::{VoxelPlaybackExecution, VoxelPlaybackFallback, VoxelPlaybackStatus};
pub use point_pool::PointAllocation;
pub use proximity::VoxelCameraFadeRange;
pub use render::{BillboardBuffers, BillboardDraw, VoxelBindGroups};
pub use rotation::{PoseSampler, RotationMethod, RotationSettings, TransportRange};
pub use schedule::{VoxelAnimSet, VoxelSpawnSet};
pub use snapshot::{BillboardCapture, VoxelDraws, VoxelSnapshot};
pub use spawn::{spawn_voxel_character, spawn_voxel_character_with_playback};

/// Common imports for spawning characters, controlling playback and observing completion.
/// Schedule input in [`VoxelAnimSet::Controls`] and read [`AnimationFinished`] after
/// [`VoxelAnimSet::Animate`]. Import specialised render and capture types from the crate root.
pub mod prelude {
    pub use crate::{
        LoopMode, PoseEvaluationPolicy, PoseSampler, RotationMethod, RotationSettings, SurfaceFade,
        TransportRange, VoxelAnimPlugin, VoxelAnimSet, VoxelCameraFade, VoxelCameraFadeRange,
        VoxelPlaybackExecution, VoxelPlaybackFallback, VoxelPlaybackPlugin, VoxelPlaybackStatus,
        VoxelRenderSettings, VoxelSpawnError, VoxelSpawnSet, VoxelSurfaceOpacity,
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

/// Packed voxels bound to the original 17-matrix rig.
pub type RwrLayout = bevy_animated_pointclouds::SkinnedVoxels<17>;
struct VoxelRenderPlugin;

impl Plugin for VoxelRenderPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(test)]
        {
            use bevy_animated_pointclouds::CloudAppExt;
            app.try_register_cloud_layout::<RwrLayout>()
                .unwrap()
                .try_register_cloud_layout::<bevy_animated_pointclouds::SkinnedVoxels<32>>()
                .unwrap();
        }
        if !app.is_plugin_added::<render::AnimatedPointCloudPlugin>() {
            app.add_plugins(render::AnimatedPointCloudPlugin);
        }
        app.init_resource::<VoxelRenderSettings>()
            .init_resource::<VoxelGeometryCache>();
        schedule::register_rendering(app);
    }
}
