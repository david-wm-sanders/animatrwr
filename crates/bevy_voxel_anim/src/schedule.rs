//! Main-world ordering shared by the plugin and its hosts.
use super::{animation, appearance, bounds, cache, poses, spawn};
use bevy::{camera::visibility::VisibilitySystems, prelude::*};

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

pub(super) fn register(app: &mut App) {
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
    .add_systems(
        Update,
        (
            cache::invalidate_geometry.in_set(VoxelSpawnSet::Geometry),
            spawn::prepare_pending_characters.in_set(VoxelSpawnSet::Prepare),
            animation::animate_skeletons.in_set(VoxelAnimSet::Animate),
            (poses::upload, appearance::update_bone_colors).in_set(VoxelAnimSet::UploadMaterials),
        ),
    )
    .add_systems(
        PostUpdate,
        bounds::update_bounds
            .after(TransformSystems::Propagate)
            .before(VisibilitySystems::CheckVisibility),
    );
}
