//! Trial shader specialisation for Plan 37. The source boundary is provisional.
//! The mesh renderer always selects [`ResolveShader::MeshOnly`]. The mixed
//! variant binds a second input only on explicitly selected render views.

mod rectangles;
pub use crate::render::{Scene as OitScene, retained_outputs};
use crate::{MsaaOitError, render::Report};
use bevy::{
    prelude::{Component, Entity, URect, UVec2, World},
    render::{
        render_resource::{
            BindGroup, BindGroupLayout, Buffer, BufferInitDescriptor, BufferUsages, CommandEncoder,
            WgpuLimits,
        },
        renderer::RenderDevice,
    },
};
pub use rectangles::CaptureGrid;
use std::{any::TypeId, borrow::Cow};

const INLINE: &str = "fn defer_replay(job: vec2u) -> bool { return false; }";

/// Phase boundaries for timestamping every capture batch in a supervised view.
#[derive(bevy::prelude::Resource)]
pub struct BatchObserver(pub fn(&World, &mut CommandEncoder, BatchPoint));

/// Marks the per-batch compute interval and the final per-view blend.
pub enum BatchPoint {
    /// Capture and header preparation are complete.
    Resolve,
    /// The batch has been resolved.
    Resolved,
    /// The final blend is ready.
    Blend,
    /// The blend has finished.
    Done,
}

/// Optional Plan 25 split resolve for devices supporting indirect compute.
/// Rebind the same provider data to the
/// consumer's inferred layout without repeating the gather or submitting work.
#[derive(Clone)]
pub struct DeepQueue {
    /// Try one subgroup per job. Unsupported devices use the scalar consumer.
    pub cooperative: bool,
    /// Job limit per batch. Excess samples finish inline.
    pub capacity: std::num::NonZeroU32,
    /// Bind the already gathered inputs to group 1 of the replay pipeline.
    pub bind: fn(&World, Entity, &BindGroupLayout) -> BindGroup,
    /// Optional verification-only `COPY_DST`, four words per batch (x, y, z, attempts).
    pub evidence: Option<Buffer>,
}

/// One complete WGSL module with the same entry points in either variant.
#[derive(Clone, Copy)]
pub enum ResolveShader<'a> {
    /// Uses only the compositor's group 0 resources.
    MeshOnly,
    /// Supplies the sample traversal functions in place of `mesh_only.wgsl`.
    /// The additional input owns group 1. Both paths share capture, sorting,
    /// deep replay and the final premultiplied blend.
    Mixed(&'a str),
}

impl ResolveShader<'_> {
    /// Check group 0 and the input's optional group 1 before GPU creation.
    pub(crate) fn check_limits(
        limits: &WgpuLimits,
        extra: Option<Bindings>,
    ) -> Result<(), MsaaOitError> {
        let (groups, last_binding, storage) = match extra {
            None => (1, 5, 3),
            Some(input) => (
                2,
                5.max(input.last),
                3_u32
                    .checked_add(input.storage)
                    .ok_or(MsaaOitError::Capacity)?,
            ),
        };
        if limits.max_bind_groups < groups
            || limits.max_bindings_per_bind_group <= last_binding
            || limits.max_storage_buffers_per_shader_stage < storage
            || limits.max_sampled_textures_per_shader_stage < 1
            || limits.max_compute_workgroup_size_x < 8
            || limits.max_compute_workgroup_size_y < 8
            || limits.max_compute_workgroup_size_z < 1
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_compute_workgroups_per_dimension < 4
        {
            return Err(MsaaOitError::Capacity);
        }
        Ok(())
    }

    /// Assemble the same source used for pipeline creation and validation.
    pub fn source(self) -> Cow<'static, str> {
        match self {
            Self::MeshOnly => Cow::Borrowed(concat!(
                "const FRONT_REPLAY = false;\nconst REPLAY_WIDTH = 1u;\nconst ORIGIN_SLOTS = 128u;\n",
                include_str!("mesh.wgsl"),
                "\n",
                include_str!("mesh_only.wgsl"),
                "\nfn defer_replay(job: vec2u) -> bool { return false; }"
            )),
            Self::Mixed(input) => Cow::Owned(Self::mixed_source(
                input,
                crate::gpu::MAX_TILES,
                QueueReplay::default(),
            )),
        }
    }

    /// Assemble the queued variant for pipeline creation and isolated shader probes.
    pub fn mixed_source(input: &str, capacity: u32, replay: QueueReplay) -> String {
        Self::queued_source(input, capacity, replay, false)
    }

    /// Select a single, fixed-size subgroup for the experimental consumer.
    /// Do not assume a lane width on devices with variable-sized subgroups.
    pub fn wave_width(device: &RenderDevice) -> Option<u32> {
        let info = device.wgpu_device().adapter_info();
        let width = info.subgroup_min_size;
        let limits = device.limits();
        (device
            .features()
            .contains(bevy::render::settings::WgpuFeatures::SUBGROUP)
            && width == info.subgroup_max_size
            && matches!(width, 16 | 32 | 64)
            && limits.max_compute_workgroup_storage_size >= 32 * width + 16
            && limits.max_compute_workgroups_per_dimension >= 1024)
            .then_some(width)
    }

    /// Use the same consumer source for the isolated work probe and real batches.
    pub fn wave_source(input: &str, capacity: u32, width: u32) -> String {
        let base = Self::queued_source(input, capacity, QueueReplay::Eight, true);
        format!(
            "const LANES = {width}u;\n{base}\n{}",
            include_str!("gpu/wave.wgsl")
        )
    }

    pub(crate) fn queued_source(
        input: &str,
        capacity: u32,
        replay: QueueReplay,
        split: bool,
    ) -> String {
        let tail = if split {
            include_str!("gpu/deep.wgsl")
        } else {
            INLINE
        };
        let front = replay == QueueReplay::NearestFirst;
        let width = match replay {
            QueueReplay::Single | QueueReplay::NearestFirst => 1,
            QueueReplay::Four => 4,
            QueueReplay::Eight => 8,
        };
        // Opt-in WGSL preamble for cooperative mixed providers. Their
        // barrier must precede the edge return and all per-pixel traversal.
        let mesh = include_str!("mesh.wgsl");
        let hook = "// @prepare_workgroup";
        let source = if input.lines().next() == Some(hook) {
            Cow::Owned(mesh.replace(hook, "prepare_workgroup(vec3u(p, lane));"))
        } else {
            Cow::Borrowed(mesh)
        };
        format!(
            "const FRONT_REPLAY = {front};\nconst REPLAY_WIDTH = {width}u;\nconst ORIGIN_SLOTS = {capacity}u;\n{source}\n{input}\n{tail}"
        )
    }
}

#[test]
fn cooperative_replay_prepares_partial_workgroups_before_the_edge_return() {
    // Even lanes outside the viewport must reach a provider's cache barrier.
    let provider = concat!(
        "// @prepare_workgroup\n",
        "fn prepare_workgroup(id: vec3u) { workgroupBarrier(); }\n",
        include_str!("mesh_only.wgsl")
    );
    let source = ResolveShader::mixed_source(provider, 128, QueueReplay::Eight);
    let entry = source.split_once("fn resolve(").unwrap().1;
    let prepare = entry.find("prepare_workgroup(vec3u(p, lane));").unwrap();
    assert!(
        prepare
            < entry
                .find("if any(p >= textureDimensions(opaque))")
                .unwrap()
    );
    let module = naga::front::wgsl::parse_str(&source).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

/// Record the producer's GPU work once per active view, then return group 1
/// for that same frame. The supplied layout comes from the mixed pipeline.
/// This trial hook runs in the render world on the compositor's encoder.
pub type Gather = fn(&World, Entity, &mut CommandEncoder, &BindGroupLayout) -> BindGroup;

/// Record the producer's own gather, ordering and blend when no mesh
/// participates. This callback never runs alongside the mixed resolve.
pub type Standalone = fn(&World, Entity, &mut CommandEncoder);

/// Extra compute resources beyond the compositor's three storage buffers.
/// Binding gaps count towards the last index, but consume no storage slots.
#[derive(Clone, Copy)]
pub struct Bindings {
    /// Highest group 1 binding number, inclusive.
    pub last: u32,
    /// Number of group 1 storage buffers.
    pub storage: u32,
}

/// Workspace trial. One render-world component type identifies one immutable
/// shader and binding layout. Use a distinct type for a different layout.
/// Camera data and scratch belong to the component, never the pipeline cache.
pub trait FragmentProvider: Component {
    /// Device requirements for the provider's group 1.
    const BINDINGS: Bindings;
    /// Exact replay for CPU tile lists. The registration type keys the pipeline cache.
    const CPU_REPLAY: QueueReplay = QueueReplay::Single;
    /// Record the input work and bind its current buffers on the same encoder.
    const GATHER: Gather;
    /// Draw alone with no participating mesh, or over Bevy's ordinary meshes
    /// on a reported preparation failure. Overflow rejects the whole overlay.
    const STANDALONE: Standalone;

    /// Supply `Cursor`, `begin_sample`, `next_key` and `colour`. Traversal must be
    /// repeatable from a copied cursor for exact replay of deep samples.
    fn shader() -> String;
}

// Erase the type once at registration. No per-fragment Rust dispatch or
// device handles here. Cached pipelines live in the device's Routes resource.
pub(crate) struct Registration {
    pub storage: u32,
    pub key: TypeId,
    pub shader: fn() -> String,
    pub cpu_replay: QueueReplay,
    pub gather: Gather,
    pub standalone: Standalone,
}

/// Pixel origins (y, x) mapped to stable triangle indices for the capture pass.
pub type TileLists = std::collections::BTreeMap<(u32, u32), Vec<u32>>;

/// Verification hook. Inputs are grid dimensions and half-open tile rectangles
/// in draw order. The last rectangle reserves cloud coverage without a draw ID.
pub type TileBuilder = dyn Fn(UVec2, &[URect]) -> Result<TileLists, MsaaOitError> + Send + Sync;

/// Plan 25 trial. Each batch covers consecutive tiles or a rectangular
/// scissor. The GPU assigns dense slots within the batch.
#[derive(Clone)]
pub struct TileQueue {
    /// One spill cursor and one pair of pixel coordinates per slot in the strip.
    pub headers: Buffer,
    /// One four-word dispatch per batch. Per-tile capture appends draw records.
    pub commands: Buffer,
    /// Per tile, the compact slot, first ID, retry selector and optional batch tag.
    pub mapping: Buffer,
    /// Bounded and exact lists. Rectangular capture leaves both unbound.
    pub ids: [Buffer; 2],
    /// Sticky rejection of the exact list, copied before any capture.
    pub failed: Buffer,
    /// False exercises the same lists with padded direct resolve.
    pub indirect: bool,
}

/// Build a complete device-resident queue from the same projected rectangles.
pub type QueueBuilder = dyn Fn(UVec2, &[URect]) -> Result<TileQueue, MsaaOitError> + Send + Sync;

/// Optional producer recorded once on this view's encoder, before capture.
/// The buffers and bindings must belong to this prepared view.
pub type QueueRecorder = std::sync::Arc<dyn Fn(&mut CommandEncoder) + Send + Sync>;

/// Plan 25 D.7. Return ready buffers or defer their construction to Bevy.
pub type QueuePreparation = dyn Fn(UVec2, &[URect]) -> Result<(TileQueue, Option<QueueRecorder>), MsaaOitError>
    + Send
    + Sync;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueueCapture {
    Tiles,
    Masked,
    Rectangles,
}

/// Exact traversal after the eight local keys overflow. Mesh-only views use Single.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QueueReplay {
    /// Select one farthest remaining contributor on each scan.
    #[default]
    Single,
    /// Reverse the complete order and accumulate transmittance.
    NearestFirst,
    /// Select up to four contributors in reference order per scan.
    Four,
    /// Select up to eight contributors in reference order per scan.
    Eight,
}

/// Select one extra provider on a render-world view. Without this component
/// the compositor uses only its own mesh list, without an extra bind group.
#[derive(Component)]
pub struct ProviderView {
    pub(crate) input: &'static Registration,
    pub(crate) bounds: Option<URect>,
    pub(crate) regions: Vec<URect>,
    pub(crate) trial: Option<Box<TileBuilder>>,
    pub(crate) queue: Option<(u32, Box<QueuePreparation>)>,
    pub(crate) defer_bins: bool,
    pub(crate) capture: QueueCapture,
    pub(crate) replay: QueueReplay,
    pub(crate) deep: Option<DeepQueue>,
}

impl ProviderView {
    /// Attach alongside the matching input component. Missing inputs reject
    /// the request before ownership of Bevy's mesh draws changes.
    pub fn new<P: FragmentProvider>(device: &RenderDevice) -> Result<Self, MsaaOitError> {
        ResolveShader::check_limits(&device.limits(), Some(P::BINDINGS))?;
        Ok(Self {
            input: const {
                &Registration {
                    storage: P::BINDINGS.storage,
                    key: TypeId::of::<P>(),
                    shader: P::shader,
                    cpu_replay: P::CPU_REPLAY,
                    gather: P::GATHER,
                    standalone: P::STANDALONE,
                }
            },
            bounds: None,
            regions: Vec::new(),
            trial: None,
            queue: None,
            defer_bins: false,
            capture: QueueCapture::Tiles,
            replay: QueueReplay::default(),
            deep: None,
        })
    }

    /// Compare nearest-first replay only for queued mixed samples exceeding
    /// the eight local keys. The ordinary and fallback paths stay unchanged.
    pub fn set_queue_front_replay(&mut self, enabled: bool) {
        self.set_queue_replay(if enabled {
            QueueReplay::NearestFirst
        } else {
            QueueReplay::Single
        });
    }

    /// Choose an exact replay strategy without changing shallow samples.
    pub fn set_queue_replay(&mut self, replay: QueueReplay) {
        self.replay = replay;
        self.deep = None;
    }

    /// Queue ninth-key overflows for eight-key replay. Insufficient binding or
    /// dispatch limits keep replay inline. Changing strategy clears this trial.
    pub fn set_deep_queue(&mut self, config: DeepQueue) {
        self.replay = QueueReplay::Eight;
        self.deep = Some(config);
    }

    /// Check an experimental list builder against the CPU bins on bounded
    /// views before passing its lists to hardware capture. Full views bypass it.
    pub fn set_tile_trial(&mut self, builder: Box<TileBuilder>) {
        self.queue = None;
        self.defer_bins = false;
        self.trial = Some(builder);
    }

    /// Use GPU lists for bounded views. Full-view controls, insufficient
    /// fragment budgets and builder capacity failures keep the CPU path.
    pub fn set_queue_trial(&mut self, builder: Box<QueueBuilder>) {
        self.set_queue_batch(32, builder);
    }

    /// Set the physical tiles per resolve, independently of the ID capacity
    /// per tile. The builder must emit headers and commands for this width.
    /// Unsupported widths or budgets leave the view on its CPU bins.
    pub fn set_queue_batch(&mut self, width: u32, builder: Box<QueueBuilder>) {
        self.set_queue_preparation(
            width,
            false,
            Box::new(move |grid, spans| builder(grid, spans).map(|queue| (queue, None))),
        );
    }

    /// Skip hardware capture outside the projected mesh spans for queued
    /// views. Cloud reservations still participate in the compute resolve.
    pub fn set_capture_mask(&mut self, enabled: bool) {
        self.capture = if enabled {
            QueueCapture::Masked
        } else {
            QueueCapture::Tiles
        };
    }

    /// Draw original triangles once per rectangular batch. The queue producer
    /// must use [`CaptureGrid`] and set mapping.w to batch + 1 for occupied
    /// tiles and zero for unused entries on every build.
    pub fn set_rectangular_capture(&mut self) {
        self.capture = QueueCapture::Rectangles;
    }

    /// Prepare the experimental queue with optional same-encoder recording.
    /// With deferred bins, a capacity rejection rebuilds the CPU fallback
    /// from the projected spans before taking any mesh draws.
    pub fn set_queue_preparation(
        &mut self,
        width: u32,
        defer_bins: bool,
        builder: Box<QueuePreparation>,
    ) {
        self.defer_bins = defer_bins;
        self.trial = None;
        self.queue = Some((width, builder));
    }

    /// Update the half-open cloud rectangle before this view's preparation.
    /// Passing None restores full-view coverage without changing the provider.
    pub fn set_bounds(&mut self, bounds: Option<URect>) {
        self.regions.clear();
        self.bounds = bounds;
    }

    /// Restrict CPU bins to the union of conservative half-open pixel regions.
    /// Empty input restores full coverage. Multiple regions use CPU bins.
    pub fn set_regions(&mut self, regions: Vec<URect>) {
        self.bounds = None;
        self.regions = regions;
    }

    /// Restrict additional tiles to a conservative, half-open screen rectangle.
    /// Mesh tiles are always included. Refresh the bounds whenever the camera,
    /// target or contributors change. Omit them for moving fixtures.
    #[must_use]
    pub const fn with_bounds(mut self, bounds: URect) -> Self {
        self.bounds = Some(bounds);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_binding_indices_and_storage_counts_before_compilation() {
        // Include a layout with sparse bindings unlike the voxel producer.
        for (input, groups, bindings, buffers) in [
            (None, 1, 6, 3),
            (
                Some(Bindings {
                    last: 10,
                    storage: 1,
                }),
                2,
                11,
                4,
            ),
            (
                Some(Bindings {
                    last: 13,
                    storage: 5,
                }),
                2,
                14,
                8,
            ),
        ] {
            let limits = WgpuLimits {
                max_bind_groups: groups,
                max_bindings_per_bind_group: bindings,
                max_storage_buffers_per_shader_stage: buffers,
                ..Default::default()
            };
            assert_eq!(ResolveShader::check_limits(&limits, input), Ok(()));
            for short in [
                WgpuLimits {
                    max_bind_groups: groups - 1,
                    ..limits.clone()
                },
                WgpuLimits {
                    max_bindings_per_bind_group: bindings - 1,
                    ..limits.clone()
                },
                WgpuLimits {
                    max_storage_buffers_per_shader_stage: buffers - 1,
                    ..limits.clone()
                },
                WgpuLimits {
                    max_compute_invocations_per_workgroup: 63,
                    ..limits
                },
            ] {
                assert_eq!(
                    ResolveShader::check_limits(&short, input),
                    Err(MsaaOitError::Capacity)
                );
            }
        }
    }
}

/// Optional render-world CPU samples for the supervised single-view trial.
/// Drain between windows. Leave absent in ordinary rendering and serial runs.
#[derive(bevy::prelude::Resource, Default)]
pub struct CpuProfile {
    samples: std::sync::Mutex<Vec<(&'static str, f64)>>,
    bins: std::sync::Mutex<Option<BinSample>>,
    pub(crate) queued_draws: std::sync::atomic::AtomicU32,
    pub(crate) batch_instances: std::sync::atomic::AtomicU64,
}

enum BinSample {
    Ready(BinCounts),
    Deferred(Vec<URect>),
}

/// Conservative per-view counts from the single-view CPU probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinCounts {
    /// Triangle IDs across all mesh tile lists, including repeated IDs.
    pub references: usize,
    /// Tiles containing at least one triangle reference.
    pub mesh: usize,
    /// Distinct tiles after including the extra provider.
    pub scheduled: usize,
}

impl CpuProfile {
    /// Triangle instances sent by direct rectangular draws in the last capture.
    pub fn batch_instances(&self) -> u64 {
        self.batch_instances
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Hardware draws encoded in the latest single-view tile capture.
    pub fn queued_draws(&self) -> u32 {
        self.queued_draws.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(crate) fn record_bins(&self, counts: BinCounts) {
        if let Ok(mut bins) = self.bins.lock() {
            *bins = Some(BinSample::Ready(counts));
        }
    }

    pub(crate) fn record_spans(&self, spans: Vec<URect>) {
        if let Ok(mut bins) = self.bins.lock() {
            *bins = Some(BinSample::Deferred(spans));
        }
    }

    /// Last successful binning step. Reconstruct deferred coverage only when
    /// explicitly requested outside the timing window.
    pub fn last_bins(&self) -> Option<BinCounts> {
        match self.bins.lock().ok()?.as_ref()? {
            BinSample::Ready(counts) => Some(*counts),
            BinSample::Deferred(spans) => {
                let mut bins = crate::geometry::Bins::default();
                let mesh = bins.populate(spans).ok()?;
                Some(BinCounts {
                    references: bins.tiles.values().map(Vec::len).sum(),
                    mesh,
                    scheduled: bins.tiles.len(),
                })
            }
        }
    }

    /// Record a completed host interval in milliseconds.
    pub fn record(&self, name: &'static str, start: std::time::Instant) {
        let ms = start.elapsed().as_secs_f64() * 1000.;
        if let Ok(mut rows) = self.samples.lock() {
            rows.push((name, ms));
        }
    }

    /// Take the measurements accumulated since the last call.
    pub fn take(&self) -> Vec<(&'static str, f64)> {
        self.samples
            .lock()
            .map_or_else(|_| Vec::new(), |mut rows| std::mem::take(&mut *rows))
    }
}

/// Opt a render-world view into bounded tile batching for the 5I comparison.
#[derive(Component, Default)]
pub struct TileBatching {
    tiles: std::sync::atomic::AtomicUsize,
    batches: std::sync::atomic::AtomicUsize,
    pub(crate) merge_runs: bool,
    pub(crate) instance_triangles: bool,
    runs: std::sync::atomic::AtomicUsize,
    scissors: std::sync::atomic::AtomicUsize,
    draws: std::sync::atomic::AtomicUsize,
}

impl TileBatching {
    /// Share a capture scissor across touching tiles with identical draw lists.
    pub fn horizontal_runs() -> Self {
        Self {
            merge_runs: true,
            ..Self::default()
        }
    }

    /// Combine horizontal runs and draw each consecutive range of triangle IDs
    /// as instances. Gaps and out-of-order keys always start a new draw.
    pub fn instanced_runs() -> Self {
        Self {
            instance_triangles: true,
            ..Self::horizontal_runs()
        }
    }

    pub(crate) fn record_capture(&self, runs: usize, scissors: usize, draws: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.runs.store(runs, Relaxed);
        self.scissors.store(scissors, Relaxed);
        self.draws.store(draws, Relaxed);
    }

    /// Nonempty runs, scissor changes and draws in the last encoded capture.
    /// Read after the synchronous render update has finished.
    pub fn capture_counts(&self) -> (usize, usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (
            self.runs.load(Relaxed),
            self.scissors.load(Relaxed),
            self.draws.load(Relaxed),
        )
    }

    pub(crate) fn record(&self, tiles: usize, batches: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.tiles.store(tiles, Relaxed);
        self.batches.store(batches, Relaxed);
    }

    /// Tile and batch counts from the last preparation. Read after the
    /// synchronous render update has finished.
    pub fn counts(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.tiles.load(Relaxed), self.batches.load(Relaxed))
    }
}

/// Single-view diagnostic experiment. While installed, GPU rejection is immediate
/// but CPU reports are deferred until the caller removes and finishes the batch.
/// Install only for a bounded window on a synchronous test renderer.
#[derive(bevy::prelude::Resource)]
#[must_use]
pub struct StatusBatch {
    words: Buffer,
    reports: std::sync::Mutex<Vec<Report>>,
}

impl StatusBatch {
    const CAPACITY: usize = 128;

    /// Initialise unused slots to an invalid value so a missed copy cannot pass.
    pub fn new(device: &RenderDevice) -> Self {
        Self {
            words: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("OIT supervised status window"),
                contents: &[0xff; Self::CAPACITY * 4],
                usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            }),
            reports: std::sync::Mutex::new(Vec::with_capacity(Self::CAPACITY)),
        }
    }

    /// A full batch leaves subsequent frames on the normal reporting path.
    pub(crate) fn record(
        &self,
        encoder: &mut CommandEncoder,
        lists: &Buffer,
        report: &Report,
    ) -> bool {
        let Ok(mut reports) = self.reports.lock() else {
            return false;
        };
        if reports.len() == Self::CAPACITY {
            return false;
        }
        encoder.copy_buffer_to_buffer(lists, 0, &self.words, reports.len() as u64 * 4, 4);
        reports.push(report.clone());
        true
    }

    /// Fetch the used prefix once, then publish diagnostics in submission order.
    /// Returns each flag, including overflows followed by successful frames.
    pub fn finish(
        self,
        read: impl FnOnce(&Buffer, u64) -> Vec<u32>,
    ) -> Result<Vec<u32>, MsaaOitError> {
        let reports = self
            .reports
            .into_inner()
            .map_err(|_| MsaaOitError::Readback)?;
        if reports.is_empty() {
            return Ok(Vec::new());
        }
        let flags = read(&self.words, reports.len() as u64 * 4);
        if reports.len() != flags.len() || flags.iter().any(|&flag| flag > 1) {
            for report in reports {
                report.finish(Err(MsaaOitError::Readback));
            }
            return Err(MsaaOitError::Readback);
        }
        for (report, &flag) in reports.into_iter().zip(&flags) {
            report.finish(if flag == 0 {
                Ok(())
            } else {
                Err(MsaaOitError::Overflow)
            });
        }
        Ok(flags)
    }
}
