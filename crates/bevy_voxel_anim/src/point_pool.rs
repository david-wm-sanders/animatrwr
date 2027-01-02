//! Immutable point ranges. Only consumers own the records and the page handle.
//! The allocator keeps weak references so eviction cannot invalidate a live draw.
#[cfg(test)]
pub(crate) mod tests;

use super::point_buffer::{VoxelPoint8, pack_allocation};
use super::{AllocationError, VoxelGeometryCache};
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderSystems,
        render_asset::{RenderAssets, prepare_assets},
        renderer::RenderQueue,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
};
use bevy_rwr_assets::VoxelPoint;
use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
};

/// The existing RWR allocation stays specialised to eight-byte points.
pub type PointAllocation = Lease<VoxelPoint8>;
pub(super) type PointPool = Pool<VoxelPoint8>;
pub(super) type Uploads = PageUploads<VoxelPoint8>;

/// Strong lease on a model's range. The page can grow without moving the range.
/// Clones share an identity, even across cache eviction and snapshot capture.
#[derive(Clone)]
pub struct Lease<P>(Arc<Allocation<P>>);

struct Allocation<P> {
    page: Arc<Handle<ShaderBuffer>>,
    offset: u32,
    opaque: bool,
    required_matrices: u32,
    // Retain the packed bytes to repopulate a replacement render device.
    records: Box<[P]>,
    revision: u64,
}

impl<P> Lease<P> {
    // Cached during packing. Never scan a range again to bind another pose.
    pub(super) fn required_matrices(&self) -> u32 {
        self.0.required_matrices
    }

    pub(super) fn opaque(&self) -> bool {
        self.0.opaque
    }

    #[cfg(feature = "static-cloud")]
    pub(super) fn records(&self) -> &[P] {
        &self.0.records
    }

    // A recycled offset on the same GPU page can contain a different model.
    pub(super) fn revision(&self) -> u64 {
        self.0.revision
    }

    /// Offset from the beginning of the page, in records of the page format.
    pub fn point_offset(&self) -> u32 {
        self.0.offset
    }

    /// Number of consecutive records in model order.
    pub fn point_count(&self) -> usize {
        self.0.records.len()
    }
}

// Access to the storage page does not confer ownership of any particular range.
impl<P> std::ops::Deref for Lease<P> {
    type Target = Handle<ShaderBuffer>;
    fn deref(&self) -> &Self::Target {
        &self.0.page
    }
}

impl<P> PartialEq for Lease<P> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl<P> Eq for Lease<P> {}

impl<P> std::fmt::Debug for Lease<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PointAllocation")
            .field("page", &self.id())
            .field("offset", &self.point_offset())
            .field("count", &self.point_count())
            .finish()
    }
}

struct Page<P> {
    handle: Weak<Handle<ShaderBuffer>>,
    capacity: u32,
    slots: BTreeMap<u32, Slot<P>>,
}

struct Slot<P> {
    end: u32,
    owner: Weak<Allocation<P>>,
}

type Placement<'a, P> = (&'a mut Page<P>, Arc<Handle<ShaderBuffer>>, u32);

impl<P> Page<P> {
    // Scan in address order. Dropping neighbouring slots joins their holes.
    fn first_fit(&self, count: u32, limit: u32) -> Option<u32> {
        let mut start = 0u32;
        for (&offset, slot) in &self.slots {
            if start.checked_add(count)? <= offset {
                return Some(start);
            }
            start = slot.end;
        }
        (start.checked_add(count)? <= limit).then_some(start)
    }
}

pub(super) struct Pool<P> {
    limit: u32,
    pages: Vec<Page<P>>,
    revision: u64,
}

impl<P> Default for Pool<P> {
    fn default() -> Self {
        Self {
            limit: page_limit::<P>(u64::MAX, u64::MAX),
            pages: Vec::new(),
            revision: 0,
        }
    }
}

fn page_limit<P>(buffer_bytes: u64, binding_bytes: u64) -> u32 {
    // Each record draws six indices. The packed CPU slice must fit in isize.
    let bytes = buffer_bytes.min(binding_bytes).min(isize::MAX as u64);
    u32::try_from((bytes / (size_of::<P>() as u64)).min(u64::from(u32::MAX / 6)))
        .unwrap_or_default()
}

impl<P> Pool<P> {
    pub(super) fn configure_renderer(&mut self, buffer_bytes: u64, binding_bytes: u64) {
        self.limit = page_limit::<P>(buffer_bytes, binding_bytes);
    }
}

impl PointPool {
    pub(super) fn allocate(
        &mut self,
        points: &[VoxelPoint],
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<PointAllocation, AllocationError> {
        self.insert(points.len(), buffers, || pack_allocation(points))
    }
}

impl<P> Pool<P> {
    pub(super) fn insert(
        &mut self,
        len: usize,
        buffers: &mut Assets<ShaderBuffer>,
        pack: impl FnOnce() -> (Box<[P]>, bool, u32),
    ) -> Result<Lease<P>, AllocationError> {
        if len == 0 {
            return Err(AllocationError::EmptyRange);
        }
        let limit = self.limit;
        let count = u32::try_from(len).ok().filter(|&n| n <= limit).ok_or(
            AllocationError::PointPageLimit {
                requested: len,
                limit,
            },
        )?;
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(AllocationError::CounterExhausted)?;
        self.pages.retain_mut(|page| {
            page.slots.retain(|_, slot| slot.owner.strong_count() != 0);
            !page.slots.is_empty()
        });
        let (page, handle, offset) = self.place(count, buffers)?;
        let end = offset
            .checked_add(count)
            .ok_or(AllocationError::RangeOverflow)?;
        let (records, opaque, required_matrices) = pack();
        assert_eq!(records.len(), len, "packer changed the point count");
        let allocation = Arc::new(Allocation {
            page: handle,
            offset,
            opaque,
            required_matrices,
            records,
            revision,
        });
        page.slots.insert(
            offset,
            Slot {
                end,
                owner: Arc::downgrade(&allocation),
            },
        );
        self.revision = revision;
        Ok(Lease(allocation))
    }

    fn place(
        &mut self,
        count: u32,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<Placement<'_, P>, AllocationError> {
        // Prefer free space on any page before growing a tail. Never compact
        // live slots, since extracted frames can still refer to their offsets.
        let limit = self.limit;
        for grow in [false, true] {
            for (index, page) in self.pages.iter().enumerate() {
                let Some(offset) = page.first_fit(count, if grow { limit } else { page.capacity })
                else {
                    continue;
                };
                let Some(handle) = page.handle.upgrade() else {
                    continue;
                };
                let page = &mut self.pages[index];
                if grow {
                    let required = offset
                        .checked_add(count)
                        .ok_or(AllocationError::RangeOverflow)?;
                    // Keep at most 25% spare on growth. Bevy coalesces
                    // same-frame resizes before preparing a page.
                    let grown = page.capacity.saturating_add(page.capacity / 4);
                    let capacity = required.max(grown).min(limit);
                    buffers
                        .get_mut(handle.as_ref())
                        .ok_or(AllocationError::MissingPage)?
                        .resize(u64::from(capacity) * (size_of::<P>() as u64));
                    page.capacity = capacity;
                }
                return Ok((page, handle, offset));
            }
        }

        let mut buffer =
            ShaderBuffer::with_size(u64::from(count) * (size_of::<P>() as u64), default());
        buffer.label = "voxel point page".into();
        buffer.copy_on_resize = true;
        let handle = Arc::new(buffers.add(buffer));
        let index = self.pages.len();
        self.pages.push(Page {
            handle: Arc::downgrade(&handle),
            capacity: count,
            slots: BTreeMap::new(),
        });
        Ok((&mut self.pages[index], handle, 0))
    }
}

// Reset the upload cursor on each device, including after device loss.
#[derive(Resource)]
pub(super) struct PageUploads<P> {
    revision: u64,
    pending: Vec<Lease<P>>,
}

impl<P> Default for PageUploads<P> {
    fn default() -> Self {
        Self {
            revision: 0,
            pending: Vec::new(),
        }
    }
}
impl<P: bytemuck::Pod> PageUploads<P> {
    pub(super) fn collect(&mut self, pool: &Pool<P>) {
        if self.revision == pool.revision {
            return;
        }
        for page in &pool.pages {
            for slot in page.slots.values() {
                if let Some(range) = slot.owner.upgrade()
                    && range.revision > self.revision
                {
                    self.pending.push(Lease(range));
                }
            }
        }
        self.revision = pool.revision;
    }

    // A resident page may still be waiting for growth or a recycled slot's
    // first write. Only acknowledge a draw once the entire range is ready.
    pub(super) fn ready_page(
        &self,
        range: &Lease<P>,
        pages: &RenderAssets<GpuShaderBuffer>,
    ) -> Option<bevy::render::render_resource::BufferId> {
        if range.0.revision > self.revision || self.pending.contains(range) {
            return None;
        }
        let page = &pages.get(range.id())?.buffer;
        let end = u64::from(range.point_offset()) + range.point_count() as u64;
        (end <= page.size() / (size_of::<P>() as u64)).then(|| page.id())
    }

    pub(super) fn write(&mut self, pages: &RenderAssets<GpuShaderBuffer>, queue: &RenderQueue) {
        self.pending.retain(|range| {
            let Some(page) = pages.get(range.id()) else {
                return true;
            };
            let start = u64::from(range.point_offset()) * (size_of::<P>() as u64);
            let bytes = bytemuck::cast_slice(&range.0.records);
            if start + bytes.len() as u64 > page.buffer.size() {
                return true;
            }
            // ShaderBuffer prepares and submits any resize copy first. Queue
            // ordering also protects earlier frames still reading recycled slots.
            queue.write_buffer(&page.buffer, start, bytes);
            false
        });
    }
}

fn extract(cache: Extract<Res<VoxelGeometryCache>>, mut uploads: ResMut<Uploads>) {
    uploads.collect(&cache.pool);
}

fn upload(
    mut uploads: ResMut<Uploads>,
    pages: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
) {
    uploads.write(&pages, &queue);
}

pub(super) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<Uploads>()
        .add_systems(ExtractSchedule, extract)
        // Raster admission checks every range immediately after QueueMeshes.
        // Write new slots after page growth but before that check, including
        // the first frame that switches from a single model to a full grid.
        .add_systems(
            Render,
            upload
                .in_set(RenderSystems::QueueMeshes)
                .after(prepare_assets::<GpuShaderBuffer>),
        );
}
