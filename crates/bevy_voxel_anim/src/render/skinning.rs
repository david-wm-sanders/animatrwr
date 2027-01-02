//! Skin the visible union once before all cameras draw.
mod dispatch;
use super::{BillboardBuffers, instances};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::{
        GpuResourceAppExt, Render, RenderSystems,
        render_resource::{Buffer, BufferDescriptor, BufferUsages, DownlevelFlags, WgpuLimits},
        renderer::{RenderAdapter, RenderDevice},
    },
};
use core::ops::Range;
pub(super) use dispatch::{DrawState, Pipelines, Prepared};

const CENTRE_BYTES: u64 = size_of::<Vec4>() as u64;

pub(super) fn register(app: &mut SubApp) {
    app.init_gpu_resource::<SkinningScratch>()
        .init_gpu_resource::<Pipelines>()
        .init_gpu_resource::<dispatch::Prepared>();
    app.add_systems(
        Render,
        (prepare, dispatch::run)
            .chain()
            .after(instances::prepare)
            .after(super::bindings::prepare)
            .in_set(RenderSystems::PrepareBindGroups),
    );
}

fn centre_limit(limits: &WgpuLimits, compute: bool) -> u32 {
    // Vertex stage uses instances, points, centres, offsets and Bevy visibility.
    if !compute
        || limits.max_compute_workgroup_size_x < 128
        || limits.max_compute_invocations_per_workgroup < 128
        || limits.max_compute_workgroups_per_dimension == 0
        || limits.max_storage_buffers_per_shader_stage < 5
    {
        return 0;
    }
    let bytes = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size);
    u32::try_from(bytes / CENTRE_BYTES).unwrap_or(u32::MAX)
}

#[derive(Resource)]
pub(super) struct SkinningScratch {
    limit: u32,
    // Indexed by character slot, never by pose slot or pooled point offset.
    // Masked draws reserve a range even when every camera culls the character.
    ranges: Vec<Range<u32>>,
    buffer: Option<Buffer>,
    overflow: bool,
}

pub(super) fn device_limit(world: &World) -> u32 {
    adapter_limit(
        world.resource::<RenderAdapter>(),
        world.resource::<RenderDevice>(),
    )
}

pub(super) fn adapter_limit(adapter: &RenderAdapter, device: &RenderDevice) -> u32 {
    let limits = device.limits();
    let compute = adapter
        .get_downlevel_capabilities()
        .flags
        .contains(DownlevelFlags::COMPUTE_SHADERS);
    centre_limit(&limits, compute)
}

impl FromWorld for SkinningScratch {
    fn from_world(world: &mut World) -> Self {
        let limits = world.resource::<RenderDevice>().limits();
        let limit = device_limit(world);
        info!(
            "Voxel skinning storage_buffers={} max_binding_bytes={} max_buffer_bytes={} workgroup_x={} invocations={} groups_per_dimension={} max_centres={limit}",
            limits.max_storage_buffers_per_shader_stage,
            limits.max_storage_buffer_binding_size,
            limits.max_buffer_size,
            limits.max_compute_workgroup_size_x,
            limits.max_compute_invocations_per_workgroup,
            limits.max_compute_workgroups_per_dimension,
        );
        Self {
            limit,
            ranges: Vec::new(),
            buffer: None,
            overflow: false,
        }
    }
}

// Collect counts first so extraction order and the number of cameras cannot
// change offsets. Each frame owns a fresh mapping even if the buffer survives.
fn map_ranges(
    ranges: &mut Vec<Range<u32>>,
    visible: impl Iterator<Item = (u32, usize)>,
    limit: u32,
) -> Option<u32> {
    ranges.clear();
    for (slot, count) in visible {
        if count == 0 {
            continue;
        }
        let slot = slot as usize;
        if slot >= ranges.len() {
            ranges.resize(slot + 1, 0..0);
        }
        ranges[slot] = 0..u32::try_from(count).ok()?;
    }
    let mut total = 0u32;
    for range in ranges {
        let count = range.end;
        if count > 0 {
            let start = total;
            total = total.checked_add(count)?;
            if total > limit {
                return None;
            }
            *range = start..total;
        }
    }
    Some(total)
}

impl SkinningScratch {
    pub(super) fn posed_centres(&self) -> Option<(&Buffer, &[Range<u32>])> {
        Some((self.buffer.as_ref()?, &self.ranges))
    }
    fn update(&mut self, device: &RenderDevice, visible: impl Iterator<Item = (u32, usize)>) {
        if self.limit == 0 {
            return;
        }
        self.overflow = false;
        let Some(required) = map_ranges(&mut self.ranges, visible, self.limit) else {
            self.overflow = true;
            // An oversized union must never expose a partially mapped frame.
            self.ranges.clear();
            warn_once!("Voxel skinning scratch exceeds device capacity, retaining vertex skinning");
            return;
        };
        let capacity = self.buffer.as_ref().map_or(0, |b| b.size() / CENTRE_BYTES);
        if u64::from(required) <= capacity {
            return;
        }
        // Fit the first grid exactly. Leave headroom on subsequent growth.
        let next = u64::from(required)
            .max(capacity + capacity / 2)
            .min(u64::from(self.limit));
        let mut usage = BufferUsages::STORAGE;
        #[cfg(feature = "static-cloud")]
        {
            usage |= BufferUsages::COPY_DST;
        }
        if cfg!(test) {
            usage |= BufferUsages::COPY_SRC;
        }
        self.buffer = Some(device.create_buffer(&BufferDescriptor {
            label: Some("voxel posed centres"),
            size: next * CENTRE_BYTES,
            usage,
            mapped_at_creation: false,
        }));
        debug!("Voxel skinning scratch required={required} capacity={next} previous={capacity}");
    }
}

/// Only installed for masked skinning. Unavailable masks invalidate the frame.
#[derive(Resource, Default)]
pub(super) struct SkinningMask {
    pub(super) buffer: Option<Buffer>,
    pub(super) changed: bool,
    pub(super) issue: Option<crate::VoxelRenderIssue>,
}

// Range assignment and job construction must see exactly the same characters.
#[derive(SystemParam)]
pub(super) struct Draws<'w, 's> {
    #[cfg(feature = "static-cloud")]
    statics: Option<Res<'w, super::static_cloud::Clouds>>,
    #[cfg(feature = "static-cloud")]
    bindings: Option<Res<'w, super::static_draw::Bindings>>,
    visible: Query<'w, 's, (Entity, &'static BillboardBuffers)>,
    mask: Option<Res<'w, SkinningMask>>,
    candidates: Option<Res<'w, super::visibility::Candidates>>,
}

impl Draws<'_, '_> {
    #[cfg(feature = "static-cloud")]
    fn fixed(&self) -> impl Iterator<Item = (Entity, &super::static_cloud::Cloud)> {
        self.statics
            .iter()
            .filter(|_| {
                self.mask.is_none()
                    && self
                        .bindings
                        .as_ref()
                        .is_some_and(|g| !g.cameras.is_empty())
            })
            .flat_map(|s| s.ready.iter().map(|(&e, c)| (e, c)))
    }

    fn iter(&self) -> impl Iterator<Item = (Entity, &BillboardBuffers)> {
        let candidates = self.candidates.as_deref().filter(|_| self.mask.is_some());
        candidates
            .is_none()
            .then(|| self.visible.iter())
            .into_iter()
            .flatten()
            .chain(
                candidates
                    .into_iter()
                    .flat_map(super::visibility::Candidates::iter),
            )
    }
}

pub(super) fn prepare(
    mut scratch: ResMut<SkinningScratch>,
    device: Res<RenderDevice>,
    table: Res<instances::CloudInstanceTable>,
    draws: Draws,
) {
    if draws
        .mask
        .as_deref()
        .is_some_and(|mask| mask.buffer.is_none())
    {
        scratch.ranges.clear();
        return;
    }
    let sizes = draws.iter().map(|(e, b)| (e, b.points.point_count()));
    #[cfg(feature = "static-cloud")]
    let sizes = sizes.chain(draws.fixed().map(|(e, c)| (e, c.points.point_count())));
    scratch.update(
        &device,
        sizes.filter_map(|(entity, count)| Some((table.slot(entity)?, count))),
    );
}

#[cfg(test)]
mod tests;
