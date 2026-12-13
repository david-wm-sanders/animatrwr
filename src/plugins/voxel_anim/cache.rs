//! Immutable render assets shared by characters using the same source model.
use super::bounds::BoneBounds;
use super::mesh::{build_voxel_billboard_mesh, build_voxel_point_buffer, geometry_bytes};
use crate::assets::VoxelModelAsset;
use bevy::{prelude::*, render::storage::ShaderBuffer};
use std::collections::HashMap;

#[derive(Clone)]
pub(super) struct CachedVoxelGeometry {
    pub mesh: Handle<Mesh>,
    pub points: Handle<ShaderBuffer>,
    pub bounds: BoneBounds,
    bytes: usize,
}

/// Only the derived assets are held strongly. Dropping the last source handle
/// lets Bevy unload the model and evict its geometry, even outside the viewer.
#[derive(Resource, Default)]
pub(crate) struct VoxelGeometryCache {
    entries: HashMap<AssetId<VoxelModelAsset>, CachedVoxelGeometry>,
    pub(crate) hits: usize,
    pub(crate) misses: usize,
}

impl VoxelGeometryCache {
    pub(super) fn get_or_create(
        &mut self,
        id: AssetId<VoxelModelAsset>,
        model: &VoxelModelAsset,
        meshes: &mut Assets<Mesh>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> CachedVoxelGeometry {
        use std::collections::hash_map::Entry;
        match self.entries.entry(id) {
            Entry::Occupied(entry) => {
                self.hits += 1;
                entry.get().clone()
            }
            Entry::Vacant(entry) => {
                self.misses += 1;
                entry
                    .insert(CachedVoxelGeometry {
                        mesh: meshes.add(build_voxel_billboard_mesh(&model.points)),
                        points: buffers.add(build_voxel_point_buffer(&model.points)),
                        bounds: BoneBounds::new(&model.points),
                        bytes: geometry_bytes(model.points.len()),
                    })
                    .clone()
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn payload_bytes(&self) -> usize {
        self.entries.values().map(|geometry| geometry.bytes).sum()
    }
}

// Active render children keep their handles. Only subsequent spawns rebuild.
pub(super) fn invalidate_geometry(
    mut events: MessageReader<AssetEvent<VoxelModelAsset>>,
    mut cache: ResMut<VoxelGeometryCache>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Modified { id }
            | AssetEvent::Removed { id }
            | AssetEvent::Unused { id } => {
                cache.entries.remove(id);
            }
            AssetEvent::Added { .. } | AssetEvent::LoadedWithDependencies { .. } => {}
        }
    }
}
