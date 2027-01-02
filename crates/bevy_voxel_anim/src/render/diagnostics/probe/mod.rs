//! Hardware ownership replay and synchronous readback for the offline probe.
use super::{MAX_DRAWS, compaction, visibility};
use crate::render::{
    BillboardBuffers, DrawBillboard, GpuCloudInstance, VoxelBindGroups,
    instances::CloudInstanceTable, shared_index_buffer::SharedIndexBuffer,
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
        view::{ExtractedView, NoIndirectDrawing},
    },
};
use bevy::{ecs::system::SystemParam, render::RenderApp};
use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

mod pipelines;
mod redraw;
mod sweep;
use pipelines::Pipelines;

const MAX_POINTS: u32 = 16_384;
const HEADER: usize = 528;
const MSAA: usize = 4;

/// Insert before installing `VoxelAnimPlugin` with compute/direct. The feature alone
/// never requests readback. The host holds each pose until the result arrives.
#[derive(Resource, Clone)]
pub struct VisibilityProbe {
    size: UVec2,
    tile: u32,
    redraw: bool,
    expect_empty: bool,
    pending: Option<Request>,
}

#[derive(Clone)]
enum Request {
    Compare(Arc<OnceLock<Frame>>),
    Hardware {
        main_only: bool,
        result: Arc<OnceLock<HardwareFrame>>,
    },
}

/// Unresolved hardware samples for one frozen view, in raster draw order.
pub struct HardwareFrame {
    /// Slot and pre-depth footprint of every submitted character.
    pub draws: Vec<HardwareDraw>,
    /// Four IDs per pixel, encoded as in [`Frame::reference`].
    pub owners: Vec<u32>,
    /// Reverse-Z float bits in the same lane order.
    pub depths: Vec<u32>,
}

/// Point-local sample counts before depth testing.
pub struct HardwareDraw {
    /// Main-world billboard child.
    pub entity: Entity,
    /// Cloud instance table slot encoded in the owner.
    pub slot: u32,
    /// One pair per point in main, outline order.
    pub hits: Vec<[u32; 2]>,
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
            redraw: false,
            expect_empty: false,
            pending: None,
        }
    }

    /// Also compare unfiltered and indirect posed billboards on private targets.
    /// Requires indirect execution and nonzero first-instance support.
    #[must_use]
    pub fn with_redraw(mut self) -> Self {
        self.redraw = true;
        self
    }

    /// Request one comparison, releasing the previous result.
    pub fn capture(&mut self) {
        self.expect_empty = false;
        self.pending = Some(Request::Compare(default()));
    }

    /// Verify a culled view after a populated redraw. Only redraw counters
    /// are returned, since there are no points to rasterise or compact.
    pub fn capture_empty(&mut self) {
        assert!(self.redraw, "empty controls require redraw");
        self.capture();
        self.expect_empty = true;
    }

    /// Poll the last request. A new request clears this result.
    pub fn frame(&self) -> Option<&Frame> {
        let Request::Compare(frame) = self.pending.as_ref()? else {
            return None;
        };
        frame.get()
    }

    /// Capture per-layer footprints and winners without running compute visibility.
    /// Hold the camera and poses fixed until [`Self::hardware_frame`] is ready.
    pub fn capture_hardware(&mut self, main_only: bool) {
        self.expect_empty = false;
        self.pending = Some(Request::Hardware {
            main_only,
            result: default(),
        });
    }

    /// Poll the most recent hardware-only request.
    pub fn hardware_frame(&self) -> Option<&HardwareFrame> {
        let Request::Hardware { result, .. } = self.pending.as_ref()? else {
            return None;
        };
        result.get()
    }
}

/// Character in opaque draw order.
pub struct CharacterDraw {
    /// Cloud instance table row (independent of pose and model).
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

/// Results of the hardware comparison before and after the 4× MSAA resolve.
pub struct RedrawStats {
    /// Number of consecutive compatible command runs submitted.
    pub runs: usize,
    /// Samples with an owner in the unfiltered posed-centre draw.
    pub occupied: u32,
    /// Mismatched sample counts in owner, depth and colour order.
    pub differences: [u32; 3],
    /// Resolved control pixels different from transparent black.
    pub occupied_pixels: u32,
    /// Resolved RGBA pixels that differed between the two draws.
    pub pixel_differences: u32,
}

/// Hardware and compute results for one 4× MSAA view, before resolve.
/// Occupancy bitsets interleave main and outline words for each 32 points.
#[derive(Default)]
pub struct Frame {
    /// Submitted characters, in tie-breaking order.
    pub draws: Vec<CharacterDraw>,
    /// Present only when the indirect hardware comparison ran.
    pub redraw: Option<RedrawStats>,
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

pub(in crate::render) fn register(app: &mut App) {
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
    bin: usize,
    slot: u32,
    entity: Entity,
    count: u32,
    group: &'a BindGroup,
    posed: &'a BindGroup,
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
    views: Query<
        'w,
        's,
        (
            &'static ExtractedView,
            &'static MeshViewBindGroup,
            Has<NoIndirectDrawing>,
        ),
    >,
    state: crate::render::skinning::DrawState<'w>,
    phases: Res<'w, ViewBinnedRenderPhases<Opaque3d>>,
    functions: Res<'w, DrawFunctions<Opaque3d>>,
    table: Res<'w, CloudInstanceTable>,
    indices: Res<'w, SharedIndexBuffer>,
    bindings: Res<'w, VoxelBindGroups>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    buffers: Query<'w, 's, &'static BillboardBuffers>,
    scratch: Res<'w, crate::render::skinning::SkinningScratch>,
    prepared: Res<'w, crate::render::skinning::Prepared>,
}

fn measure(req: Res<VisibilityProbe>, mut probe: Local<Option<Pipelines>>, inputs: Inputs) {
    let Some(pending) = &req.pending else { return };
    if req.frame().is_some() || req.hardware_frame().is_some() {
        return;
    }
    let Some((view, group, restricted)) = inputs
        .views
        .iter()
        .find(|(v, ..)| v.viewport.zw() == req.size)
    else {
        return;
    };
    if req.expect_empty {
        // A truly empty phase has no skinning work or bindings. Never treat
        // a missing pipeline or an unprepared character as an empty frame.
        let Some(phase) = inputs.phases.get(&view.retained_view_entity) else {
            return;
        };
        let draw = inputs.functions.read().id::<DrawBillboard>();
        assert!(
            !phase.non_mesh_items.iter().any(|((batch, _), bin)| {
                batch.draw_function == draw && !bin.entities.is_empty()
            }),
            "expected all characters outside the view"
        );
        let Some(redraw) = probe
            .as_ref()
            .and_then(|p| p.redraw.as_ref())
            .and_then(|p| p.ready(&inputs.cache))
        else {
            return;
        };
        if let Request::Compare(frame) = pending {
            let _ = frame.set(replay::empty(&inputs, &redraw, req.size));
        }
        return;
    }
    if matches!(inputs.prepared.work, crate::VoxelSkinningWork::None) {
        return;
    }
    let Some((centres, ranges)) = inputs.scratch.posed_centres() else {
        return;
    };
    let Some(rows) = inputs.table.row_buffer() else {
        return;
    };
    let Some((base, draws)) = inputs.draws(view, req.redraw) else {
        return;
    };
    let posed = if req.redraw {
        assert!(!restricted, "redraw probe needs an indirect-capable view");
        let Some(id) = inputs.state.probe_variant(base) else {
            return;
        };
        Some(id)
    } else {
        None
    };
    let cache = &inputs.cache;
    let p = probe.get_or_insert_with(|| {
        Pipelines::new(
            base,
            posed,
            &inputs.device,
            &inputs.adapter,
            cache,
            &inputs.server,
        )
    });
    let [Some(coverage), Some(owners)] = p.ids.map(|id| cache.get_render_pipeline(id)) else {
        return;
    };
    let redraw = if let Some(pipelines) = &p.redraw {
        let Some(ready) = pipelines.ready(cache) else {
            return;
        };
        Some(ready)
    } else {
        None
    };

    let context = Replay {
        device: &inputs.device,
        queue: &inputs.queue,
        redraw,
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
    match pending {
        Request::Compare(frame) => {
            let _ = frame.set(context.capture(&req));
        }
        Request::Hardware { result, .. } => {
            let _ = result.set(context.hardware(&req));
        }
    }
}

impl Inputs<'_, '_> {
    fn draws(
        &self,
        view: &ExtractedView,
        redraw: bool,
    ) -> Option<(
        bevy::render::render_resource::CachedRenderPipelineId,
        Vec<Draw<'_>>,
    )> {
        let phase = self.phases.get(&view.retained_view_entity)?;
        let draw = self.functions.read().id::<DrawBillboard>();
        let mut draws = Vec::new();
        let mut base = None;
        for (bin_index, ((batch, _), bin)) in phase.non_mesh_items.iter().enumerate() {
            if batch.draw_function != draw {
                continue;
            }
            self.cache.get_render_pipeline(batch.pipeline)?;
            // The probe specialises one pipeline for one fixed 4x MSAA view.
            assert_eq!(*base.get_or_insert(batch.pipeline), batch.pipeline);
            for (&main, &entity) in &bin.entities {
                let b = self.buffers.get(entity).ok()?;
                let points = self.pages.get(b.points.id())?;
                let poses = self.pages.get(&b.poses)?;
                let group = self.bindings.get(points.buffer.id(), poses.buffer.id())?;
                let (index, format, count) = self.indices.prefix(b.points.point_count())?;
                let instances = self.table.draw(entity)?.instances;
                let slot = instances.start / 2;
                assert!(
                    slot < MAX_DRAWS && count <= MAX_POINTS * 6 && instances.end == slot * 2 + 2
                );
                draws.push(Draw {
                    bin: bin_index,
                    slot,
                    entity: main.id(),
                    count,
                    group,
                    index,
                    format,
                    instances,
                    posed: if redraw {
                        self.state
                            .probe_binding((points.buffer.id(), Some(poses.buffer.id())))?
                    } else {
                        group
                    },
                });
            }
        }
        if draws.is_empty() {
            return None;
        }
        Some((base?, draws))
    }
}

struct Replay<'a> {
    redraw: Option<redraw::Ready<'a>>,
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
