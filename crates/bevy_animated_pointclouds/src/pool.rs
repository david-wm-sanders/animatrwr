//! Typed page leases, placement and device-local upload cursors.
use bevy::{
    prelude::*,
    render::{
        render_asset::RenderAssets,
        renderer::RenderQueue,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
};
use thiserror::Error;

/// Failure to reserve storage for a character or its shared geometry.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum AllocationError {
    #[error("Invalid coordinate or matrix index in point {index}")]
    InvalidRecord { index: usize },
    #[error("Missing point cloud asset")]
    MissingSource,
    /// No free pose slot remains at the effective device limit.
    #[error("Pose table full ({limit} character slots)")]
    PoseTableFull {
        /// Maximum simultaneous character poses.
        limit: u32,
    },
    /// Empty point ranges cannot back a billboard draw.
    #[error("Cannot allocate an empty point range")]
    EmptyRange,
    /// A single model must fit on one page.
    #[error("Cannot allocate {requested} voxel points on a page of up to {limit} records")]
    PointPageLimit {
        /// Requested number of points.
        requested: usize,
        /// Maximum number of points per page.
        limit: u32,
    },
    /// Allocation identities cannot be reused while draws may still reference them.
    #[error("Point allocation counter exhausted")]
    CounterExhausted,
    /// The exclusive end of the point range cannot be represented.
    #[error("Point range overflow")]
    RangeOverflow,
    /// The storage buffer disappeared before a page could grow.
    #[error("Missing point storage page")]
    MissingPage,
}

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
    records: Arc<Box<[P]>>,
    revision: u64,
}

impl<P> Lease<P> {
    // Cached during packing. Never scan a range again to bind another pose.
    pub fn required_matrices(&self) -> u32 {
        self.0.required_matrices
    }

    pub fn opaque(&self) -> bool {
        self.0.opaque
    }

    pub(crate) fn shares_records(&self, records: &Arc<Box<[P]>>) -> bool {
        Arc::ptr_eq(&self.0.records, records)
    }
    pub fn records(&self) -> &[P] {
        &self.0.records
    }

    // A recycled offset on the same GPU page can contain a different model.
    pub fn revision(&self) -> u64 {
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

pub struct Pool<P> {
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

pub fn page_limit<P>(buffer_bytes: u64, binding_bytes: u64) -> u32 {
    // Each record draws six indices. The packed CPU slice must fit in isize.
    if size_of::<P>() == 0 {
        return 0;
    }
    let bytes = buffer_bytes.min(binding_bytes).min(isize::MAX as u64);
    u32::try_from((bytes / (size_of::<P>() as u64)).min(u64::from(u32::MAX / 6)))
        .unwrap_or_default()
}

impl<P> Pool<P> {
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
    pub fn limit(&self) -> u32 {
        self.limit
    }
    pub fn configure_renderer(&mut self, buffer_bytes: u64, binding_bytes: u64) {
        self.limit = page_limit::<P>(buffer_bytes, binding_bytes);
    }
}

impl<P> Pool<P> {
    pub fn insert(
        &mut self,
        len: usize,
        buffers: &mut Assets<ShaderBuffer>,
        pack: impl FnOnce() -> (Box<[P]>, bool, u32),
    ) -> Result<Lease<P>, AllocationError> {
        self.insert_shared(len, buffers, || {
            let (points, opaque, required) = pack();
            (Arc::new(points), opaque, required)
        })
    }
    pub(crate) fn insert_shared(
        &mut self,
        len: usize,
        buffers: &mut Assets<ShaderBuffer>,
        pack: impl FnOnce() -> (Arc<Box<[P]>>, bool, u32),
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
pub struct PageUploads<P> {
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
    pub fn pending(&self) -> &[Lease<P>] {
        &self.pending
    }
    #[doc(hidden)]
    pub fn clear_for_trial(&mut self) {
        self.pending.clear();
    }
    pub fn collect(&mut self, pool: &Pool<P>) {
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
    pub fn ready_page(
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

    pub fn write(&mut self, pages: &RenderAssets<GpuShaderBuffer>, queue: &RenderQueue) {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overflow_is_rejected_before_placement() {
        let mut p = Pool::<u32>::default();
        let mut buffers = Assets::default();
        let _lease = p
            .insert(1, &mut buffers, || (Box::new([1]), true, 0))
            .unwrap();
        assert_eq!(p.pages[0].first_fit(u32::MAX, u32::MAX), None);
        p.revision = u64::MAX;
        assert_eq!(
            p.insert(1, &mut buffers, || (Box::new([1]), true, 0)),
            Err(AllocationError::CounterExhausted)
        );
        assert_eq!(buffers.len(), 1);
    }
}
