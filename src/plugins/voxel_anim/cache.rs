//! Immutable render assets shared by characters using the same source model.
use super::bounds::BoneBounds;
use super::mesh::{
    build_voxel_billboard_mesh, build_voxel_point_buffer, geometry_bytes, point_buffer_bytes,
};
use super::point_cloud::{VoxelHollowing, surface_points};
use crate::assets::VoxelModelAsset;
use bevy::{prelude::*, render::storage::ShaderBuffer};
use std::collections::HashMap;

/// Snapshot the counts with the render handles, including across source reloads.
#[derive(Component, Clone, Copy, Default)]
pub(crate) struct VoxelCounts {
    pub source: usize,
    pub gpu: usize,
}

impl VoxelCounts {
    pub(crate) fn reduction_percent(self) -> f64 {
        100.0 * (self.source - self.gpu) as f64 / self.source.max(1) as f64
    }
}

impl std::iter::Sum for VoxelCounts {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |total, counts| Self {
            source: total.source + counts.source,
            gpu: total.gpu + counts.gpu,
        })
    }
}

#[derive(Clone)]
pub(super) struct CachedVoxelGeometry {
    pub mesh: Handle<Mesh>,
    pub points: Handle<ShaderBuffer>,
    pub bounds: BoneBounds,
    pub counts: VoxelCounts,
}

struct SharedMesh {
    handle: Handle<Mesh>,
    variants: usize,
}

/// Only the derived assets are held strongly. Dropping the last source handle
/// lets Bevy unload the model and evict its geometry, even outside the viewer.
#[derive(Resource, Default)]
pub(crate) struct VoxelGeometryCache {
    entries: HashMap<(AssetId<VoxelModelAsset>, VoxelHollowing), CachedVoxelGeometry>,
    // Viewer meshes contain only placeholders and local quad indices. Each
    // model's material supplies the actual positions, colours and bone indices.
    viewer_meshes: Option<HashMap<usize, SharedMesh>>,
    pub(crate) meshes_built: usize,
    pub(crate) hits: usize,
    pub(crate) misses: usize,
}

impl VoxelGeometryCache {
    // Only the viewer opts into sharing billboard meshes across models.
    pub(crate) fn for_viewer() -> Self {
        Self {
            viewer_meshes: Some(HashMap::new()),
            ..default()
        }
    }

    pub(super) fn get_or_create(
        &mut self,
        id: AssetId<VoxelModelAsset>,
        model: &VoxelModelAsset,
        filter: VoxelHollowing,
        meshes: &mut Assets<Mesh>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> CachedVoxelGeometry {
        use std::collections::hash_map::Entry;
        match self.entries.entry((id, filter)) {
            Entry::Occupied(entry) => {
                self.hits += 1;
                entry.get().clone()
            }
            Entry::Vacant(entry) => {
                self.misses += 1;
                let (mesh, points) = if let Some(shared) = &mut self.viewer_meshes {
                    let points = surface_points(&model.points, filter);
                    let mesh = shared.entry(points.len()).or_insert_with(|| {
                        self.meshes_built += 1;
                        SharedMesh {
                            handle: meshes.add(build_voxel_billboard_mesh(&points)),
                            variants: 0,
                        }
                    });
                    mesh.variants += 1;
                    (mesh.handle.clone(), points)
                } else {
                    self.meshes_built += 1;
                    let mesh = meshes.add(build_voxel_billboard_mesh(&model.points));
                    (mesh, std::borrow::Cow::Borrowed(model.points.as_slice()))
                };
                entry
                    .insert(CachedVoxelGeometry {
                        mesh,
                        points: buffers.add(build_voxel_point_buffer(&points)),
                        bounds: BoneBounds::new(&model.points),
                        counts: VoxelCounts {
                            source: model.points.len(),
                            gpu: points.len(),
                        },
                    })
                    .clone()
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn payload_bytes(&self) -> usize {
        if let Some(shared) = &self.viewer_meshes {
            return shared
                .iter()
                .map(|(&points, mesh)| {
                    geometry_bytes(points) + (mesh.variants - 1) * point_buffer_bytes(points)
                })
                .sum();
        }
        self.entries
            .values()
            .map(|geometry| geometry_bytes(geometry.counts.gpu))
            .sum()
    }

    #[cfg(test)]
    pub(crate) fn counts(&self) -> VoxelCounts {
        self.entries.values().map(|geometry| geometry.counts).sum()
    }

    fn remove(&mut self, id: AssetId<VoxelModelAsset>) {
        use VoxelHollowing::{Disabled, Faces, Neighbours};
        for filter in [Disabled, Faces, Neighbours] {
            let Some(geometry) = self.entries.remove(&(id, filter)) else {
                continue;
            };
            let Some(shared) = &mut self.viewer_meshes else {
                continue;
            };
            let count = geometry.counts.gpu;
            if let Some(mesh) = shared.get_mut(&count) {
                mesh.variants -= 1;
                if mesh.variants == 0 {
                    shared.remove(&count);
                }
            }
        }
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
                cache.remove(*id);
            }
            AssetEvent::Added { .. } | AssetEvent::LoadedWithDependencies { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsing::parse_voxel_model;

    #[test]
    fn equal_sized_viewer_models_share_only_the_mesh_until_the_last_eviction() {
        let mut cache = VoxelGeometryCache::for_viewer();
        let filter = VoxelHollowing::Neighbours;
        let models = Assets::<VoxelModelAsset>::default();
        let mut meshes = Assets::<Mesh>::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut model =
            parse_voxel_model(include_str!("../../assets/soldier_agent_female_xmas.model"))
                .unwrap();
        let first = models.reserve_handle();
        let second = models.reserve_handle();
        let a = cache.get_or_create(first.id(), &model, filter, &mut meshes, &mut buffers);
        model.points[0].color = LinearRgba::BLACK;
        let b = cache.get_or_create(second.id(), &model, filter, &mut meshes, &mut buffers);
        assert_eq!(a.mesh, b.mesh);
        assert_ne!(a.points, b.points);
        assert_eq!((cache.meshes_built, cache.misses), (1, 2));
        let n = a.counts.gpu;
        assert!(n < model.points.len());
        assert_eq!(
            cache.payload_bytes(),
            geometry_bytes(n) + point_buffer_bytes(n)
        );

        cache.remove(first.id());
        assert_eq!(cache.payload_bytes(), geometry_bytes(n));
        let reused = cache.get_or_create(second.id(), &model, filter, &mut meshes, &mut buffers);
        assert_eq!(reused.mesh, b.mesh);
        assert_eq!(reused.points, b.points);
        cache.remove(second.id());
        assert_eq!(cache.payload_bytes(), 0);
        let rebuilt = cache.get_or_create(first.id(), &model, filter, &mut meshes, &mut buffers);
        assert_ne!(rebuilt.mesh, a.mesh);
    }
}
