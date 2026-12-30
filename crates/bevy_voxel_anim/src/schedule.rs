//! Main-world ordering shared by the plugin and its hosts.
use super::{
    VoxelPlaybackStatus, VoxelRenderPlugin, animation, appearance, bounds, cache, poses, spawn,
};
use bevy::{camera::visibility::VisibilitySystems, prelude::*};

/// Ordered phases in Bevy's `Update` schedule. Controls and debug drawing are extension points.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelAnimSet {
    /// Apply input and select characters before spawning.
    Controls,
    /// Resolve pending assets and create skeletons, with children when rendering.
    Spawn,
    /// Advance players, publish completions and sample poses according to
    /// [`crate::PoseEvaluationPolicy`]. Read the resulting state after this set.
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
    /// Apply device limits and evict stale geometry before preparing new characters.
    Geometry,
    /// Resolve pending characters before animation in the same update.
    Prepare,
}

pub(super) fn register_playback(app: &mut App) {
    let rendered = app.is_plugin_added::<VoxelRenderPlugin>();
    if !rendered {
        VoxelPlaybackStatus::install(app);
    }
    let playback = animation::animate_skeletons.in_set(VoxelAnimSet::Animate);
    #[cfg(all(feature = "parallel-playback", not(target_arch = "wasm32")))]
    let playback = if app.world().resource::<VoxelPlaybackStatus>().effective
        == crate::VoxelPlaybackExecution::Parallel
    {
        animation::workers::animate.in_set(VoxelAnimSet::Animate)
    } else {
        playback
    };
    let playback = if rendered {
        playback.after(animation::culling::select)
    } else {
        playback
    };
    #[cfg(test)]
    let playback = playback.run_if(not(resource_exists::<animation::parallel::Workers>));
    // Keep the extension points ordered even when a host adds no systems to them.
    // Chaining also makes deferred spawns visible to the next dependent set.
    app.configure_sets(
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
    .add_systems(Update, playback);

    if !rendered {
        app.add_systems(
            Update,
            spawn::prepare_playback.in_set(VoxelSpawnSet::Prepare),
        );
    }
}

pub(super) fn register_rendering(app: &mut App) {
    // Rendering registers first. Playback reuses the same startup decision.
    VoxelPlaybackStatus::install(app);
    let upload = poses::upload.in_set(VoxelAnimSet::UploadMaterials);
    #[cfg(all(feature = "parallel-playback", not(target_arch = "wasm32")))]
    let upload = if app.world().resource::<VoxelPlaybackStatus>().effective
        == crate::VoxelPlaybackExecution::Parallel
    {
        poses::staging::upload.in_set(VoxelAnimSet::UploadMaterials)
    } else {
        upload
    };
    let bounds = bounds::update_bounds
        .after(TransformSystems::Propagate)
        .before(VisibilitySystems::CheckVisibility);
    #[cfg(test)]
    let upload = upload.run_if(not(resource_exists::<animation::parallel::StageRows>));
    #[cfg(test)]
    let bounds = bounds.run_if(not(resource_exists::<animation::parallel::WorkerBounds>));
    app.init_resource::<animation::culling::ClipBounds>()
        .add_systems(
            Update,
            (
                (
                    spawn::rendered::configure_limits,
                    cache::invalidate_geometry,
                )
                    .chain()
                    .in_set(VoxelSpawnSet::Geometry),
                spawn::rendered::prepare.in_set(VoxelSpawnSet::Prepare),
                animation::culling::select.in_set(VoxelAnimSet::Animate),
                upload,
                appearance::update_bone_colors.in_set(VoxelAnimSet::UploadMaterials),
            ),
        )
        .add_systems(PostUpdate, bounds);
}
