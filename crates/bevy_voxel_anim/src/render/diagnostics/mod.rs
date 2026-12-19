//! Opt-in per-sample visibility comparisons for the headless research example.
//! Diagnostic passes use private targets, synchronise with the GPU and never time draws.
use super::{
    BillboardBuffers, Character, DrawBillboard, VoxelBindGroups, characters::CharacterTable,
    shared_index_buffer::SharedIndexBuffer,
};
use bevy::{
    core_pipeline::core_3d::Opaque3d,
    pbr::MeshViewBindGroup,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderSystems,
        render_asset::RenderAssets,
        render_phase::{DrawFunctions, ViewBinnedRenderPhases},
        render_resource::{BindGroup, Buffer, IndexFormat, PipelineCache, RenderPipeline},
        renderer::{RenderAdapter, RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
        view::ExtractedView,
    },
};
use bevy::{ecs::system::SystemParam, render::RenderApp};
use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

mod compaction;
mod pipelines;
use pipelines::Pipelines;

const MAX_DRAWS: u32 = 512;
const MAX_POINTS: u32 = 16_384;
const HEADER: usize = 528;
const MSAA: usize = 4;

/// Insert before installing `VoxelAnimPlugin` with compute/direct. The feature alone
/// never requests readback. The host holds each pose until the result arrives.
#[derive(Resource, Clone)]
pub struct VisibilityProbe {
    size: UVec2,
    tile: u32,
    pending: Option<Arc<OnceLock<Frame>>>,
}

impl VisibilityProbe {
    /// The tile is the maximum billboard footprint, in pixels along one axis.
    /// The diagnostic supports the two reference resolutions and three tile sizes.
    pub fn new(size: UVec2, tile: u32) -> Self {
        assert!(matches!(size.to_array(), [800, 600] | [1920, 1080]));
        assert!(matches!(tile, 8 | 16 | 64));
        Self {
            size,
            tile,
            pending: None,
        }
    }

    /// Request one comparison, releasing the previous result.
    pub fn capture(&mut self) {
        self.pending = Some(Arc::new(OnceLock::new()));
    }

    /// Poll the last request. A new request clears this result.
    pub fn frame(&self) -> Option<&Frame> {
        self.pending.as_ref()?.get()
    }
}

/// Character in opaque draw order.
pub struct CharacterDraw {
    /// Character table row (independent of pose and model).
    pub slot: u32,
    /// Entity in the main world.
    pub entity: Entity,
    /// Number of model-local points.
    pub points: u32,
    /// One mask per local point, combining main and outline. From low to high
    /// bits, each margin (0, 1, 2, 4 subpixel units) holds six depth tests
    /// (0, 1, 2, 4, 8, 16 ULPs behind the nearest reliable occluder).
    pub candidates: Vec<u32>,
    /// Number of validated local indices in this draw's GPU-written prefix.
    pub survivors: u32,
    /// Start of this character's reserved region in the per-view remap.
    pub remap_start: u32,
}

/// Hardware and compute results for one 4× MSAA view, before resolve.
/// Occupancy bitsets interleave main and outline words for each 32 points.
pub struct Frame {
    /// Submitted characters, in tie-breaking order.
    pub draws: Vec<CharacterDraw>,
    /// Hardware coverage before depth rejection, 1024 words per slot.
    pub coverage: Vec<u32>,
    /// Hardware winners after depth rejection, same layout.
    pub winners: Vec<u32>,
    /// Hardware sample IDs. Zero is empty, otherwise subtract one and decode
    /// slot (bits 15+), local point (bits 1–14) and layer (bit 0).
    pub reference: Vec<u32>,
    /// Hardware coverage hits, main then outline.
    pub hits: [u32; 2],
    /// Compute-only coverage hits, main then outline.
    pub extra: [u32; 2],
    /// Hardware-only coverage hits, main then outline.
    pub missed: [u32; 2],
    ranks: Vec<u32>,
    depths: Vec<u32>,
    reference_depths: Vec<u32>,
}

impl Frame {
    /// Compute owner, absolute depth difference in float steps, and whether
    /// both winning primitives covered the sample in both rasterisers.
    pub fn prediction(&self, index: usize) -> (u32, u32, bool) {
        let packed = self.ranks[index];
        let depth = self.depths[index];
        let owner = decode_rank(packed >> 1, &self.draws);
        let ulps = (depth & 0x7fff_ffff).abs_diff(self.reference_depths[index]);
        (owner, ulps, depth >> 31 != 0 && packed & 1 == 0)
    }
}

// GPU rank follows draw, layer, then point, unlike the hardware ID's slot,
// point, layer. The order affects ties even when a shared model is instanced.
fn decode_rank(rank: u32, draws: &[CharacterDraw]) -> u32 {
    let Some(value) = rank.checked_sub(1) else {
        return 0;
    };
    let draw = &draws[(value >> 15) as usize];
    let point = value & (MAX_POINTS - 1);
    assert!(point < draw.points);
    1 + ((draw.slot << 15) | (point << 1) | ((value >> 14) & 1))
}

pub(super) fn register(app: &mut App) {
    assert_eq!(
        app.world()
            .resource::<crate::VoxelRenderPreferences>()
            .path(),
        crate::VoxelPath::ComputeDirect
    );
    bevy::asset::embedded_asset!(app, "owners.wesl");
    app.sub_app_mut(RenderApp)
        .add_systems(ExtractSchedule, copy_request)
        .add_systems(Render, measure.in_set(RenderSystems::Cleanup));
}

fn copy_request(mut commands: Commands, probe: Extract<Res<VisibilityProbe>>) {
    commands.insert_resource((**probe).clone());
}

struct Draw<'a> {
    slot: u32,
    entity: Entity,
    count: u32,
    group: &'a BindGroup,
    index: &'a Buffer,
    format: IndexFormat,
    instances: Range<u32>,
}

#[derive(SystemParam)]
struct Inputs<'w, 's> {
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    adapter: Res<'w, RenderAdapter>,
    cache: Res<'w, PipelineCache>,
    server: Res<'w, AssetServer>,
    views: Query<'w, 's, (&'static ExtractedView, &'static MeshViewBindGroup)>,
    phases: Res<'w, ViewBinnedRenderPhases<Opaque3d>>,
    functions: Res<'w, DrawFunctions<Opaque3d>>,
    table: Res<'w, CharacterTable>,
    indices: Res<'w, SharedIndexBuffer>,
    bindings: Res<'w, VoxelBindGroups>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    buffers: Query<'w, 's, &'static BillboardBuffers>,
    scratch: Res<'w, super::skinning::SkinningScratch>,
    prepared: Res<'w, super::skinning::Prepared>,
}

fn measure(req: Res<VisibilityProbe>, mut probe: Local<Option<Pipelines>>, inputs: Inputs) {
    let Some(pending) = &req.pending else { return };
    if pending.get().is_some() || matches!(inputs.prepared.work, crate::VoxelSkinningWork::None) {
        return;
    }
    let Inputs {
        device,
        queue,
        adapter,
        cache,
        server,
        views,
        phases,
        functions,
        table,
        indices,
        bindings,
        pages,
        buffers,
        scratch,
        ..
    } = inputs;
    let Some((centres, ranges)) = scratch.posed_centres() else {
        return;
    };
    let Some(rows) = table.probe_buffer() else {
        return;
    };
    let draw = functions.read().id::<DrawBillboard>();
    let mut draws = Vec::new();
    let Some((view, group)) = views.iter().find(|(v, _)| v.viewport.zw() == req.size) else {
        return;
    };
    let Some(phase) = phases.get(&view.retained_view_entity) else {
        return;
    };
    let mut base = None;
    for ((batch, _), bin) in &phase.non_mesh_items {
        if batch.draw_function != draw {
            continue;
        }
        if cache.get_render_pipeline(batch.pipeline).is_none() {
            return;
        }
        base = Some(batch.pipeline);
        for (&main, &entity) in &bin.entities {
            let Ok(b) = buffers.get(entity) else { return };
            let Some(points) = pages.get(b.points.id()) else {
                return;
            };
            let Some(poses) = pages.get(&b.poses) else {
                return;
            };
            let Some(group) = bindings.get(points.buffer.id(), poses.buffer.id()) else {
                return;
            };
            let Some((index, format, count)) = indices.prefix(b.points.point_count()) else {
                return;
            };
            let Some(row) = table.draw(entity) else {
                return;
            };
            let instances = row.instances;
            let slot = instances.start / 2;
            assert!(slot < MAX_DRAWS && count <= MAX_POINTS * 6 && instances.end == slot * 2 + 2);
            draws.push(Draw {
                slot,
                entity: main.id(),
                count,
                group,
                index,
                format,
                instances,
            });
        }
    }
    let Some(base) = base else { return };
    if draws.is_empty() {
        return;
    }
    let p = probe.get_or_insert_with(|| Pipelines::new(base, &device, &adapter, &cache, &server));
    let [Some(coverage), Some(owners)] = p.ids.map(|id| cache.get_render_pipeline(id)) else {
        return;
    };

    let context = Replay {
        device: &device,
        queue: &queue,
        pipelines: p,
        view,
        group,
        rows,
        centres,
        ranges,
        draws: &draws,
        coverage,
        owners,
    };
    let _ = pending.set(context.capture(&req));
}

struct Replay<'a> {
    device: &'a RenderDevice,
    queue: &'a RenderQueue,
    pipelines: &'a Pipelines,
    view: &'a ExtractedView,
    group: &'a MeshViewBindGroup,
    rows: &'a Buffer,
    centres: &'a Buffer,
    ranges: &'a [Range<u32>],
    draws: &'a [Draw<'a>],
    coverage: &'a RenderPipeline,
    owners: &'a RenderPipeline,
}

mod replay;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_decodes_in_draw_order_with_sparse_slots_and_both_layers() {
        let draws = [511, 0].map(|slot| CharacterDraw {
            slot,
            entity: Entity::PLACEHOLDER,
            points: MAX_POINTS,
            candidates: Vec::new(),
            survivors: 0,
            remap_start: 0,
        });
        assert_eq!(decode_rank(0, &draws), 0);
        assert_eq!(decode_rank(1, &draws), (511 << 15) + 1);
        assert_eq!(decode_rank(1 << 15, &draws), 1 << 24);
        assert_eq!(decode_rank((1 << 15) + 1, &draws), 1);
        assert_eq!(decode_rank((1 << 15) + (1 << 14) + 1, &draws), 2);
    }
}
