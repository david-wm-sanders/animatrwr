//! Immutable render assets shared by characters using the same source model.
use super::bounds::BoneBounds;
use super::point_buffer::{build_voxel_point_buffer, point_buffer_bytes};
use super::point_cloud::{VoxelHollowing, surface_points};
use bevy::{prelude::*, render::storage::ShaderBuffer};
use bevy_rwr_assets::{MAX_BONES, VoxelModelAsset};
use std::collections::HashMap;

/// Snapshot the counts with the render handles, including across source reloads.
#[derive(Component, Clone, Copy, Default)]
pub struct VoxelCounts {
    /// Total bound source voxels.
    pub source: usize,
    /// Points retained for drawing.
    pub gpu: usize,
}

impl VoxelCounts {
    /// Percentage of source points omitted.
    #[expect(
        clippy::cast_precision_loss,
        reason = "Only the displayed percentage uses floating point, counts remain exact"
    )]
    pub fn reduction_percent(self) -> f64 {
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
    pub points: Handle<ShaderBuffer>,
    pub bounds: BoneBounds,
    pub counts: VoxelCounts,
}

/// Only the derived assets are held strongly. Dropping the last source handle
/// lets Bevy unload the model and evict its geometry, even outside the viewer.
#[derive(Resource, Default)]
pub struct VoxelGeometryCache {
    entries: HashMap<(AssetId<VoxelModelAsset>, VoxelHollowing), CachedVoxelGeometry>,
    pub(super) shared_index_buffer_capacity: usize,
    pub(super) shared_index_buffer_bytes: usize,
    hits: usize,
    misses: usize,
}

impl VoxelGeometryCache {
    pub(super) fn get_or_create(
        &mut self,
        id: AssetId<VoxelModelAsset>,
        model: &VoxelModelAsset,
        filter: VoxelHollowing,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<CachedVoxelGeometry, String> {
        use std::collections::hash_map::Entry;
        Ok(match self.entries.entry((id, filter)) {
            Entry::Occupied(entry) => {
                self.hits += 1;
                entry.get().clone()
            }
            Entry::Vacant(entry) => {
                // Directly constructed models can bypass the XML binding checks.
                // Validate the full source once per variant, before hollowing.
                let bones = model.stick_particle_indices.len().min(MAX_BONES);
                if let Some((index, point)) = model
                    .points
                    .iter()
                    .enumerate()
                    .find(|(_, point)| point.bone_index as usize >= bones)
                {
                    return Err(format!(
                        "Voxel {index} references bone {} but the model has {bones} supported sticks",
                        point.bone_index
                    ));
                }
                self.misses += 1;
                let points = surface_points(&model.points, filter);
                entry
                    .insert(CachedVoxelGeometry {
                        points: buffers.add(build_voxel_point_buffer(&points)),
                        bounds: BoneBounds::new(&model.points),
                        counts: VoxelCounts {
                            source: model.points.len(),
                            gpu: points.len(),
                        },
                    })
                    .clone()
            }
        })
    }

    /// Cumulative requests served by existing variants.
    pub fn hits(&self) -> usize {
        self.hits
    }

    /// Cumulative builds of new point buffers.
    pub fn misses(&self) -> usize {
        self.misses
    }

    /// Quads available in the shared index buffer at the last render extraction.
    /// Zero before the first allocation or in apps without a render device.
    pub fn shared_index_buffer_capacity(&self) -> usize {
        self.shared_index_buffer_capacity
    }

    /// Retained index bytes, including unused capacity after a smaller model loads.
    pub fn shared_index_buffer_bytes(&self) -> usize {
        self.shared_index_buffer_bytes
    }

    /// Whether the cache holds no model variants.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of retained model variants.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Cached point records plus the shared index buffer once per device.
    pub fn payload_bytes(&self) -> usize {
        point_buffer_bytes(self.counts().gpu) + self.shared_index_buffer_bytes
    }

    /// Sum of all cached variants, including inactive ones.
    pub fn counts(&self) -> VoxelCounts {
        self.entries.values().map(|geometry| geometry.counts).sum()
    }

    fn remove(&mut self, id: AssetId<VoxelModelAsset>) {
        use VoxelHollowing::{Disabled, Faces, Neighbours};
        for filter in [Disabled, Faces, Neighbours] {
            self.entries.remove(&(id, filter));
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
    use bevy_rwr_assets::parse_voxel_model;

    #[test]
    fn equal_sized_models_keep_independent_point_buffers_across_eviction() {
        let mut cache = VoxelGeometryCache::default();
        let filter = VoxelHollowing::Neighbours;
        let models = Assets::<VoxelModelAsset>::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut model = parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap();
        let first = models.reserve_handle();
        let second = models.reserve_handle();
        let a = cache
            .get_or_create(first.id(), &model, filter, &mut buffers)
            .unwrap();
        model.points[0].color = LinearRgba::BLACK;
        let b = cache
            .get_or_create(second.id(), &model, filter, &mut buffers)
            .unwrap();
        assert_eq!(a.counts.gpu, b.counts.gpu);
        assert_ne!(a.points, b.points);
        assert_eq!(cache.misses(), 2);
        let n = a.counts.gpu;
        assert!(n < model.points.len());
        assert_eq!(cache.payload_bytes(), 2 * point_buffer_bytes(n));

        cache.remove(first.id());
        assert_eq!(cache.payload_bytes(), point_buffer_bytes(n));
        let reused = cache
            .get_or_create(second.id(), &model, filter, &mut buffers)
            .unwrap();
        assert_eq!(reused.points, b.points);
        cache.remove(second.id());
        assert_eq!(cache.payload_bytes(), 0);
        let rebuilt = cache
            .get_or_create(first.id(), &model, filter, &mut buffers)
            .unwrap();
        assert_ne!(rebuilt.points, a.points);
    }

    #[test]
    fn direct_draws_count_one_device_allocation_across_variants_and_evictions() {
        let mut cache = VoxelGeometryCache::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let model = parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap();
        let id = AssetId::default();
        let full = cache
            .get_or_create(id, &model, VoxelHollowing::Disabled, &mut buffers)
            .unwrap();
        let faces = cache
            .get_or_create(id, &model, VoxelHollowing::Faces, &mut buffers)
            .unwrap();
        assert_eq!(full.counts.gpu, model.points.len());
        assert!(faces.counts.gpu < full.counts.gpu);
        assert_ne!(full.points, faces.points);
        let bytes = point_buffer_bytes(full.counts.gpu + faces.counts.gpu);
        assert_eq!(cache.payload_bytes(), bytes);
        cache.shared_index_buffer_bytes = 196_608;
        assert_eq!(cache.payload_bytes(), bytes + 196_608);
        cache.remove(id);
        assert_eq!(cache.payload_bytes(), 196_608);
    }
}
