//! Immutable render assets shared by characters using the same source model.
use super::point_buffer::{pack_allocation, point_buffer_bytes};
use bevy_animated_pointclouds::PointCloud;
type ModelCloud = PointCloud<crate::RwrLayout>;
use super::point_pool::PointAllocation;
use bevy_animated_pointclouds::CloudPages;
type Pages = CloudPages<crate::RwrLayout>;
use super::{VoxelSpawnError, bounds::BoneBounds};
use bevy::{prelude::*, render::storage::ShaderBuffer};
use bevy_rwr_assets::{MAX_BONES, VoxelModelAsset};
use std::collections::HashMap;

/// Bound points drawn by one character, counted once across both instances.
/// Stays with the character's point buffer even if the source model reloads.
#[derive(Component, Clone, Copy, Default)]
pub struct VoxelCount(pub usize);

#[derive(Clone)]
pub(super) struct CachedVoxelGeometry {
    pub source: Handle<ModelCloud>,
    pub points: PointAllocation,
    pub bounds: BoneBounds,
    pub capsule: crate::proximity::CameraCapsule,
}

/// Only the derived assets are held strongly. Dropping the last source handle
/// lets Bevy unload the model and evict its geometry, even outside the viewer.
#[derive(Resource, Default)]
pub struct VoxelGeometryCache {
    entries: HashMap<AssetId<VoxelModelAsset>, CachedVoxelGeometry>,
    pub(super) shared_index_buffer_capacity: usize,
    pub(super) shared_index_buffer_bytes: usize,
    hits: usize,
    misses: usize,
}

impl VoxelGeometryCache {
    // An active draw keeps its original points even after a model reload.
    pub(super) fn matches(&self, id: AssetId<VoxelModelAsset>, bounds: &BoneBounds) -> bool {
        self.entries
            .get(&id)
            .is_some_and(|g| g.bounds.shares_geometry(bounds))
    }

    pub(super) fn get_or_create(
        &mut self,
        id: AssetId<VoxelModelAsset>,
        model: &VoxelModelAsset,
        buffers: &mut Assets<ShaderBuffer>,
        clouds: &mut Assets<ModelCloud>,
        pages: &mut Pages,
    ) -> Result<CachedVoxelGeometry, VoxelSpawnError> {
        use std::collections::hash_map::Entry;
        Ok(match self.entries.entry(id) {
            Entry::Occupied(entry) => {
                self.hits += 1;
                entry.get().clone()
            }
            Entry::Vacant(entry) => {
                // Directly constructed models can bypass the XML binding checks.
                let bones = model.stick_particle_indices.len().min(MAX_BONES);
                if let Some((index, point)) = model
                    .points
                    .iter()
                    .enumerate()
                    .find(|(_, point)| point.bone_index as usize >= bones)
                {
                    return Err(VoxelSpawnError::InvalidBone {
                        index,
                        bone: point.bone_index,
                        supported: bones,
                    });
                }
                let (records, opaque, _) = pack_allocation(&model.points);
                let source = clouds.add(ModelCloud::from_source(records, opaque)?);
                let points = pages.resolve(&source, clouds, buffers)?;
                let bounds = BoneBounds::new(&model.points);
                let capsule = crate::proximity::from_model(model, &bounds);
                self.misses += 1;
                entry
                    .insert(CachedVoxelGeometry {
                        source,
                        points,
                        bounds,
                        capsule,
                    })
                    .clone()
            }
        })
    }

    /// Cumulative requests served by cached models.
    pub fn hits(&self) -> usize {
        self.hits
    }

    /// Cumulative builds of new point ranges.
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

    /// Whether the cache holds no models.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of retained models.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Cached point records plus the shared index buffer once per device.
    pub fn payload_bytes(&self) -> usize {
        point_buffer_bytes(self.point_count()) + self.shared_index_buffer_bytes
    }

    /// Count each cached model once, including models with no current instances.
    pub fn point_count(&self) -> usize {
        self.entries
            .values()
            .map(|geometry| geometry.points.point_count())
            .sum()
    }

    fn remove(&mut self, id: AssetId<VoxelModelAsset>, pages: &mut Pages) {
        if let Some(old) = self.entries.remove(&id) {
            pages.remove(old.source.id());
        }
    }
}

// Active render children keep their handles. Only subsequent spawns rebuild.
pub(super) fn invalidate_geometry(
    usage: Option<Res<bevy_animated_pointclouds::IndexUsage>>,
    mut pages: ResMut<Pages>,
    mut events: MessageReader<AssetEvent<VoxelModelAsset>>,
    mut cache: ResMut<VoxelGeometryCache>,
) {
    if let Some(usage) = usage.filter(DetectChanges::is_changed) {
        cache.shared_index_buffer_capacity = usage.capacity;
        cache.shared_index_buffer_bytes = usage.bytes;
    }
    for event in events.read() {
        match event {
            AssetEvent::Modified { id }
            | AssetEvent::Removed { id }
            | AssetEvent::Unused { id } => {
                cache.remove(*id, &mut pages);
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
    fn oversized_model_does_not_publish_partial_geometry() {
        let mut cache = VoxelGeometryCache::default();
        let mut clouds = Assets::default();
        let mut pages = Pages::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let model = parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap();
        pages.pool.configure_renderer(0, 0);
        let result = cache.get_or_create(
            AssetId::default(),
            &model,
            &mut buffers,
            &mut clouds,
            &mut pages,
        );
        assert!(matches!(result,
            Err(VoxelSpawnError::Allocation(crate::AllocationError::PointPageLimit { requested, limit: 0 }))
                if requested == model.points.len()
        ));
        assert!(cache.is_empty());
        assert!(buffers.is_empty());
    }

    #[test]
    fn equal_sized_models_keep_independent_point_ranges_across_eviction() {
        let mut cache = VoxelGeometryCache::default();
        let mut clouds = Assets::default();
        let mut pages = Pages::default();
        let models = Assets::<VoxelModelAsset>::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut model = parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap();
        let first = models.reserve_handle();
        let second = models.reserve_handle();
        let a = cache
            .get_or_create(first.id(), &model, &mut buffers, &mut clouds, &mut pages)
            .unwrap();
        model.points[0].color = LinearRgba::BLACK;
        let b = cache
            .get_or_create(second.id(), &model, &mut buffers, &mut clouds, &mut pages)
            .unwrap();
        assert_eq!(a.points.point_count(), b.points.point_count());
        assert_eq!(a.points.id(), b.points.id());
        assert_eq!(b.points.point_offset() as usize, a.points.point_count());
        assert_ne!(a.points, b.points);
        assert_eq!(cache.misses(), 2);
        let n = a.points.point_count();
        assert_eq!(n, model.points.len());
        assert_eq!(cache.payload_bytes(), 2 * point_buffer_bytes(n));

        cache.remove(first.id(), &mut pages);
        assert_eq!(cache.payload_bytes(), point_buffer_bytes(n));
        let reused = cache
            .get_or_create(second.id(), &model, &mut buffers, &mut clouds, &mut pages)
            .unwrap();
        assert_eq!(reused.points, b.points);
        cache.remove(second.id(), &mut pages);
        assert_eq!(cache.payload_bytes(), 0);
        let rebuilt = cache
            .get_or_create(first.id(), &model, &mut buffers, &mut clouds, &mut pages)
            .unwrap();
        assert_ne!(rebuilt.points, a.points);
    }

    #[test]
    fn repeated_instances_share_all_points_and_count_the_index_buffer_once() {
        let mut cache = VoxelGeometryCache::default();
        let mut clouds = Assets::default();
        let mut pages = Pages::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let model = parse_voxel_model(include_str!("../examples/assets/arm.model")).unwrap();
        let id = AssetId::default();
        let first = cache
            .get_or_create(id, &model, &mut buffers, &mut clouds, &mut pages)
            .unwrap();
        let second = cache
            .get_or_create(id, &model, &mut buffers, &mut clouds, &mut pages)
            .unwrap();
        assert_eq!(first.points, second.points);
        assert_eq!(cache.len(), 1);
        assert_eq!((cache.misses(), cache.hits()), (1, 1));
        assert_eq!(cache.point_count(), model.points.len());
        let bytes = point_buffer_bytes(model.points.len());
        assert_eq!(cache.payload_bytes(), bytes);
        cache.shared_index_buffer_bytes = 196_608;
        assert_eq!(cache.payload_bytes(), bytes + 196_608);
        cache.remove(id, &mut pages);
        assert_eq!(cache.payload_bytes(), 196_608);
    }
}
