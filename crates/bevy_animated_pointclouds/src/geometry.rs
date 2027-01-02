//! Immutable typed assets. A lease keeps the very same records alive after replacement.
use crate::{
    AllocationError, CloudLayout, PointFormat, PoseFormat,
    pool::{Lease, Pool},
};
use bevy::{camera::primitives::Aabb, prelude::*, render::storage::ShaderBuffer};
use std::sync::Arc;

#[derive(Asset, TypePath)]
pub struct PointCloud<L: CloudLayout + TypePath> {
    records: Arc<Box<[L::Point]>>,
    bounds: Aabb,
    opaque: bool,
    required: u32,
}

#[derive(Component)]
#[require(Transform, Visibility)]
pub struct PointCloud3d<L: CloudLayout + TypePath>(pub Handle<PointCloud<L>>);

impl<L: CloudLayout + TypePath> PointCloud<L> {
    pub fn try_new(records: Box<[L::Point]>) -> Result<Self, AllocationError> {
        Self::from_source(records, true)
    }
    /// A translucent source remains translucent even when alpha rounds up.
    pub fn from_source(
        records: Box<[L::Point]>,
        source_opaque: bool,
    ) -> Result<Self, AllocationError> {
        if records.is_empty() {
            return Err(AllocationError::EmptyRange);
        }
        let limit = crate::pool::page_limit::<L::Point>(u64::MAX, u64::MAX);
        if records.len() > limit as usize {
            return Err(AllocationError::PointPageLimit {
                requested: records.len(),
                limit,
            });
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        let mut opaque = source_opaque;
        let mut required = 0;
        for (index, record) in records.iter().enumerate() {
            let (p, solid, count) = record.metadata();
            if !p.is_finite() || count as usize > L::Pose::MATRICES {
                return Err(AllocationError::InvalidRecord { index });
            }
            min = min.min(p);
            max = max.max(p);
            opaque &= solid;
            required = required.max(count);
        }
        let bounds = Aabb::from_min_max(min, max);
        if !bounds.center.is_finite() || !bounds.half_extents.is_finite() {
            return Err(AllocationError::InvalidRecord { index: 0 });
        }
        Ok(Self {
            records: Arc::new(records),
            bounds,
            opaque,
            required,
        })
    }
    /// Centre bounds. The draw adds its current billboard extent, or supplies posed bounds.
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }
    pub fn required_matrices(&self) -> u32 {
        self.required
    }
    pub fn opaque(&self) -> bool {
        self.opaque
    }
    fn prepare(
        &self,
        pool: &mut Pool<L::Point>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<Lease<L::Point>, AllocationError> {
        pool.insert_shared(self.records.len(), buffers, || {
            (self.records.clone(), self.opaque, self.required)
        })
    }
}

/// One resident revision per source. A failure invalidates the previous publication.
#[derive(Resource)]
pub struct CloudPages<L: CloudLayout + TypePath> {
    pub pool: Pool<L::Point>,
    resident: bevy::platform::collections::HashMap<AssetId<PointCloud<L>>, Lease<L::Point>>,
}
impl<L: CloudLayout + TypePath> Default for CloudPages<L> {
    fn default() -> Self {
        Self {
            pool: Pool::default(),
            resident: default(),
        }
    }
}
impl<L: CloudLayout + TypePath> CloudPages<L> {
    pub fn resolve(
        &mut self,
        handle: &Handle<PointCloud<L>>,
        assets: &Assets<PointCloud<L>>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<Lease<L::Point>, AllocationError> {
        let id = handle.id();
        let Some(source) = assets.get(id) else {
            self.resident.remove(&id);
            return Err(AllocationError::MissingSource);
        };
        if let Some(old) = self.resident.get(&id)
            && old.shares_records(&source.records)
            && buffers.contains(old.id())
        {
            return Ok(old.clone());
        }
        self.resident.remove(&id);
        let next = source.prepare(&mut self.pool, buffers)?;
        self.resident.insert(id, next.clone());
        Ok(next)
    }
    pub fn remove(&mut self, id: AssetId<PointCloud<L>>) {
        self.resident.remove(&id);
    }
}

/// Resolve standalone handles independently of the adapter's same-update spawn path.
/// The returned lease always belongs to the supplied immutable source revision.
impl<L: CloudLayout + TypePath> CloudPages<L> {
    pub fn current(
        &self,
        cloud: &PointCloud3d<L>,
        assets: &Assets<PointCloud<L>>,
    ) -> Option<&Lease<L::Point>> {
        let source = assets.get(&cloud.0)?;
        self.resident
            .get(&cloud.0.id())
            .filter(|range| range.shares_records(&source.records))
    }
}

pub(crate) fn prepare_handles<L: CloudLayout + TypePath>(
    mut events: MessageReader<AssetEvent<PointCloud<L>>>,
    mut pages: ResMut<CloudPages<L>>,
    assets: Res<Assets<PointCloud<L>>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    handles: Query<&PointCloud3d<L>, Without<crate::BillboardBuffers>>,
) {
    if let Some(device) = device.filter(DetectChanges::is_changed) {
        let limits = device.limits();
        pages.pool.configure_renderer(
            limits.max_buffer_size,
            limits.max_storage_buffer_binding_size,
        );
    }
    for event in events.read() {
        if let AssetEvent::Removed { id } | AssetEvent::Unused { id } = event {
            pages.remove(*id);
        }
    }
    for cloud in &handles {
        if let Err(error) = pages.resolve(&cloud.0, &assets, &mut buffers)
            && error != AllocationError::MissingSource
        {
            warn_once!("Point cloud unavailable: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PositionColour, SkinnedVoxels, StaticCloud, VoxelPoint8, pool::PageUploads};
    #[test]
    fn shared_handles_publish_only_the_current_revision() {
        use crate::CloudAppExt;
        type Cloud = PointCloud<StaticCloud>;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.try_register_cloud_layout::<StaticCloud>().unwrap();
        let make = |x| {
            Cloud::try_new(Box::new([PositionColour {
                position: [x, 0., 0.],
                colour: u32::MAX,
            }]))
            .unwrap()
        };
        let handle = app
            .world_mut()
            .resource_mut::<Assets<Cloud>>()
            .add(make(3.));
        let [a, b] =
            std::array::from_fn(|_| app.world_mut().spawn(PointCloud3d(handle.clone())).id());
        let lookup = |app: &App, e| {
            let world = app.world();
            world
                .resource::<CloudPages<StaticCloud>>()
                .current(
                    world.get::<PointCloud3d<StaticCloud>>(e).unwrap(),
                    world.resource::<Assets<Cloud>>(),
                )
                .cloned()
        };
        app.update();
        let frozen = lookup(&app, a).unwrap();
        assert_eq!(lookup(&app, b).as_ref(), Some(&frozen));
        app.world_mut()
            .resource_mut::<Assets<Cloud>>()
            .insert(handle.id(), make(5.))
            .unwrap();
        assert!(lookup(&app, a).is_none());
        app.update();
        assert_ne!(lookup(&app, a).unwrap(), frozen);
        app.world_mut()
            .resource_mut::<Assets<Cloud>>()
            .remove(handle.id());
        app.update();
        assert!(lookup(&app, b).is_none());
        assert_eq!(frozen.records()[0].position, [3., 0., 0.]);
    }
    #[test]
    fn asset_publication_and_recovery() {
        let make = |x| {
            PointCloud::<StaticCloud>::try_new(Box::new([PositionColour {
                position: [x, 0., 0.],
                colour: u32::MAX,
            }]))
        };
        assert!(make(f32::NAN).is_err());
        let mut assets = Assets::default();
        let h = assets.add(make(2.).unwrap());
        let mut pages = CloudPages::default();
        let mut buffers = Assets::default();
        let frozen = pages.resolve(&h, &assets, &mut buffers).unwrap();
        assert_eq!(frozen, pages.resolve(&h, &assets, &mut buffers).unwrap());
        assert_eq!(assets.get(&h).unwrap().bounds().center.x, 2.);
        let mut writes = PageUploads::default();
        writes.collect(&pages.pool);
        writes.collect(&pages.pool);
        assert_eq!(writes.pending().len(), 1);
        assets.insert(h.id(), make(4.).unwrap()).unwrap();
        let new = pages.resolve(&h, &assets, &mut buffers).unwrap();
        assert_ne!(new, frozen);
        assert_eq!(frozen.records()[0].position[0], 2.);
        writes.collect(&pages.pool);
        assert_eq!(writes.pending().len(), 2);
        assets.remove(h.id());
        assert_eq!(
            pages.resolve(&h, &assets, &mut buffers),
            Err(AllocationError::MissingSource)
        );
        drop(writes);
        drop(new);
        let mut recovered = PageUploads::default();
        recovered.collect(&pages.pool);
        assert_eq!(recovered.pending(), &[frozen]);
    }
    #[test]
    fn active_count_and_source_alpha() {
        let record = VoxelPoint8 {
            position_and_bone: 17 << 27,
            packed_color: u32::MAX,
        };
        assert!(PointCloud::<SkinnedVoxels<17>>::try_new(Box::new([record])).is_err());
        let asset =
            PointCloud::<SkinnedVoxels<32>>::from_source(Box::new([record]), false).unwrap();
        assert_eq!(asset.required_matrices(), 18);
        assert!(!asset.opaque());
    }
}
