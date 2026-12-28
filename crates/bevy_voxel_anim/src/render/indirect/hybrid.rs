//! Use the CPU-counted runs, but let compute write each
//! member's index count and the original point numbers behind that prefix.
use super::{DrawGroups, DrawState, Member};
use crate::render::{
    Character,
    characters::CharacterTable,
    diagnostics::{
        VisibilityMode,
        compaction::{self, Compaction, Job},
        live, visibility,
    },
    skinning::SkinningScratch,
};
use bevy::{
    camera::MainPassResolutionOverride,
    ecs::system::SystemParam,
    prelude::*,
    render::{
        ExtractSchedule, GpuResourceAppExt, MainWorld,
        camera::TemporalJitter,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer,
            BufferDescriptor, BufferUsages, CachedRenderPipelineId, ComputePipeline, PipelineCache,
            RenderPipeline, ShaderStages, WgpuLimits, binding_types::storage_buffer_read_only,
        },
        renderer::{
            PendingCommandBuffers, RenderAdapterInfo, RenderDevice, RenderGraph,
            RenderGraphSystems, RenderQueue,
        },
        settings::Backends,
        view::ExtractedView,
    },
};
use std::ops::Range;

pub(in crate::render) fn register(app: &mut SubApp) {
    super::standard::register(app);
    // A live view can upload ordinary arguments instead while warming up.
    app.init_gpu_resource::<DrawGroups>()
        .init_gpu_resource::<Hybrid>()
        .add_systems(ExtractSchedule, exchange.after(crate::VoxelStatusPublished))
        .add_systems(
            RenderGraph,
            (super::prepare, dispatch)
                .chain()
                .in_set(RenderGraphSystems::Begin)
                .before(RenderGraphSystems::Render),
        );
}

#[cfg(test)]
pub(in crate::render) fn before_compaction<M>(
    app: &mut SubApp,
    system: impl IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, M>,
) {
    app.add_systems(
        RenderGraph,
        system
            .in_set(RenderGraphSystems::Begin)
            .after(super::prepare)
            .before(dispatch),
    );
}

fn exchange(mut main: ResMut<MainWorld>, hybrid: Option<ResMut<Hybrid>>) {
    if let Some(mut hybrid) = hybrid {
        hybrid.live.exchange(&mut main);
    }
}

pub(in crate::render) struct Ready {
    pub(in crate::render) pipeline: RenderPipeline,
    pub(in crate::render) rows: BindGroup,
    pub(in crate::render) commands: Buffer,
}

#[derive(Resource)]
pub(in crate::render) struct Hybrid {
    sweep: Option<visibility::VisibilitySweep>,
    pub(super) layout: BindGroupLayoutDescriptor,
    main_scan: Option<ComputePipeline>,
    variants: [Option<(CachedRenderPipelineId, CachedRenderPipelineId)>; 3],
    live: live::Live,
    kernels: Option<(ComputePipeline, ComputePipeline)>,
    jobs: Vec<Job>,
    buffers: Option<Compaction>,
    scratch: Option<Buffer>,
}

fn supports_compaction(backend: Backends, limits: &WgpuLimits) -> bool {
    // Both backends use the 4x sample locations in projection.wgsl. Remapping
    // point indices adds a sixth vertex storage binding to the posed layout.
    (backend == Backends::VULKAN || backend == Backends::DX12)
        && limits.max_storage_buffers_per_shader_stage >= 6
        && limits.max_compute_workgroup_storage_size >= 512
}

impl FromWorld for Hybrid {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        let adapter = world.resource::<RenderAdapterInfo>();
        let limits = device.limits();
        let sweep = world.get_resource::<visibility::VisibilitySweep>().copied();
        let (cutoff_px, count_work) =
            sweep.map_or((16.0, false), |s| (f64::from(s.cutoff_px), s.count_work));
        let supported = supports_compaction(Backends::from(adapter.backend), &limits)
            && crate::render::skinning::device_limit(world) > 0;
        Self {
            sweep,
            layout: BindGroupLayoutDescriptor::new(
                "Compacted character points",
                &BindGroupLayoutEntries::with_indices(
                    ShaderStages::VERTEX,
                    (
                        (0, storage_buffer_read_only::<Character>(false)),
                        (3, storage_buffer_read_only::<u32>(false)),
                    ),
                ),
            ),
            main_scan: supported.then(|| compaction::layer_pipeline(device, 1)),
            variants: [None; 3],
            live: default(),
            kernels: supported.then(|| {
                (
                    visibility::pipeline(device, cutoff_px, count_work),
                    compaction::pipeline(device),
                )
            }),
            jobs: Vec::new(),
            buffers: None,
            scratch: None,
        }
    }
}

impl Hybrid {
    pub(super) fn preview(&self) -> (usize, Option<&'static str>) {
        match self.live.mode {
            VisibilityMode::Off | VisibilityMode::Counts => (0, None),
            VisibilityMode::Points => (1, Some("RETAINED_POINTS")),
            VisibilityMode::Depth => (2, Some("POINT_DEPTH")),
        }
    }
    fn variant(
        &mut self,
        cache: &PipelineCache,
        base: CachedRenderPipelineId,
    ) -> Option<RenderPipeline> {
        // The ordinary and statistics-only views use exactly the same shader.
        let (index, preview) = self.preview();
        let variant = &mut self.variants[index];
        if variant.is_none_or(|(old, _)| old != base) {
            let mut desc = cache.get_render_pipeline_descriptor(base).clone();
            if desc.multisample.count != 4 {
                return None;
            }
            desc.layout[2] = self.layout.clone();
            desc.vertex.shader_defs.push("COMPACTED_POINTS".into());
            if let Some(name) = preview {
                desc.vertex.shader_defs.push(name.into());
            }
            desc.label = Some("Compacted voxel billboards".into());
            *variant = Some((base, cache.queue_render_pipeline(desc)));
        }
        cache.get_render_pipeline(variant.as_ref()?.1).cloned()
    }

    // The draw reads the original character rows and the compacted point indices.
    fn bind_rows(
        &self,
        device: &RenderDevice,
        cache: &PipelineCache,
        rows: &Buffer,
        remap: &Buffer,
    ) -> BindGroup {
        device.create_bind_group(
            "Compacted character points",
            &cache.get_bind_group_layout(&self.layout),
            &BindGroupEntries::with_indices((
                (0, rows.as_entire_binding()),
                (3, remap.as_entire_binding()),
            )),
        )
    }

    fn prepare_buffers(
        &mut self,
        device: &RenderDevice,
        queue: &RenderQueue,
        capacity: usize,
        words: u32,
    ) {
        if let Some(buffers) = &mut self.buffers {
            buffers.refresh(device, queue, &self.jobs, capacity);
        } else {
            self.buffers = Some(Compaction::new(device, &self.jobs, capacity));
        }
        let bytes = u64::from(words) * 4;
        if self.scratch.as_ref().is_none_or(|b| b.size() < bytes) {
            let usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
            let usage = if self.sweep.is_some_and(|s| s.count_work) {
                usage | BufferUsages::COPY_SRC
            } else {
                usage
            };
            self.scratch = Some(device.create_buffer(&BufferDescriptor {
                label: Some("Nearest depths and per-character point masks"),
                size: bytes,
                usage,
                mapped_at_creation: false,
            }));
        }
    }
}

// One depth/mask buffer per fixed view. Pages run in order on one encoder.
// Job tables, remaps and commands still belong to individual pages.
#[cfg(test)]
pub(in crate::render) fn surface_budget(
    size: UVec2,
    members: &[Member],
    pages: &[Vec<usize>],
    ranges: &[Range<u32>],
    limits: &WgpuLimits,
) -> Option<(u64, u64)> {
    let mut jobs = Vec::new();
    let mut largest = 0;
    let mut compaction = 0_u64;
    for page in pages {
        let draws = page
            .iter()
            .map(|&i| members.get(i).cloned())
            .collect::<Option<Vec<_>>>()?;
        let (capacity, words) = plan(&mut jobs, size, &draws, ranges, limits)?;
        largest = largest.max(words);
        // Each job and each indexed indirect command occupies five words.
        compaction = compaction.checked_add(4 * (capacity as u64 + 10 * jobs.len() as u64))?;
    }
    (largest > 0).then_some((4 * u64::from(largest), compaction))
}

#[cfg(test)]
impl Hybrid {
    pub(in crate::render) fn surface_variant(
        &self,
        cache: &PipelineCache,
        owner: CachedRenderPipelineId,
    ) -> CachedRenderPipelineId {
        let mut desc = cache.get_render_pipeline_descriptor(owner).clone();
        desc.layout[2] = self.layout.clone();
        desc.vertex.shader_defs.push("COMPACTED_POINTS".into());
        cache.queue_render_pipeline(desc)
    }

    pub(in crate::render) fn surface_page(
        &self,
        world: &World,
        view: &ExtractedView,
        pipeline: &RenderPipeline,
        members: &[Member],
        scratch: &Buffer,
        encoder: &mut bevy::render::render_resource::CommandEncoder,
    ) -> Ready {
        let device = world.resource::<RenderDevice>();
        let rows = world.resource::<CharacterTable>().row_buffer().unwrap();
        let (centres, ranges) = world.resource::<SkinningScratch>().posed_centres().unwrap();
        let (visible, scan) = self.kernels.as_ref().unwrap();
        let mut jobs = Vec::new();
        let (capacity, words) = plan(
            &mut jobs,
            view.viewport.zw(),
            members,
            ranges,
            &device.limits(),
        )
        .unwrap();
        let bytes = u64::from(words) * 4;
        assert!(
            bytes <= scratch.size(),
            "rebuild the fixed view after layout growth"
        );
        let compact = Compaction::new(device, &jobs, capacity);
        // Clear depth and every live mask after the preceding page's consumers.
        encoder.clear_buffer(scratch, 0, Some(bytes));
        visibility::Dispatch {
            device,
            view,
            rows,
            centres,
            scratch,
            compact: &compact,
        }
        .record(encoder, visible, &jobs, None);
        compact.dispatch(device, encoder, scan, scratch);
        Ready {
            pipeline: pipeline.clone(),
            rows: self.bind_rows(device, world.resource(), rows, &compact.remap),
            commands: compact.commands,
        }
    }
}

// The job order must be identical to the opaque draw order. Centre offsets
// follow slot order instead, and each mask starts at a fresh word.
fn plan(
    jobs: &mut Vec<Job>,
    size: UVec2,
    members: &[Member],
    ranges: &[Range<u32>],
    limits: &WgpuLimits,
) -> Option<(usize, u32)> {
    jobs.clear();
    let draws = u32::try_from(members.len()).ok()?;
    let max_groups = limits.max_compute_workgroups_per_dimension;
    if draws == 0 || draws > crate::render::diagnostics::MAX_DRAWS || draws > max_groups / 2 {
        return None;
    }
    let mut words = size.x.checked_mul(size.y)?.checked_mul(4)?;
    if words == 0 {
        return None;
    }
    let mut capacity = 0;
    for member in members {
        let span = ranges.get(member.slot as usize)?;
        let count = member.index_count / 6;
        if count == 0
            || count.div_ceil(128) > max_groups
            || span.start.checked_add(count)? != span.end
        {
            return None;
        }
        jobs.push(Job {
            slot: member.slot,
            count,
            centre_start: span.start,
            coverage_start: 0,
            mask_start: words,
        });
        words = words.checked_add(count.div_ceil(32))?;
        capacity = capacity.max(span.end);
    }
    let max_bytes = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size);
    // Jobs and indexed commands both occupy five words per member.
    let largest = words.max(capacity).max(5 * draws);
    (u64::from(largest) * 4 <= max_bytes).then_some((capacity as usize, words))
}

// Only the ordinary infinite reverse-Z perspective projection matches the
// visibility shader. Sub-viewports and jitter need their own sample mapping.
fn supported_projection(m: Mat4, viewport: UVec4) -> bool {
    viewport.xy() == UVec2::ZERO
        && m.is_finite()
        && m.x_axis.x > 0.
        && m.y_axis.y > 0.
        && m.w_axis.z > 0.
        && m.x_axis.yzw() == Vec3::ZERO
        && m.y_axis.xzw() == Vec3::ZERO
        && m.z_axis == Vec4::NEG_W
        && m.w_axis.xyw() == Vec3::ZERO
}

#[derive(SystemParam)]
pub(super) struct Inputs<'w, 's> {
    standard: Res<'w, super::standard::Standard>,
    recorder: Option<Res<'w, bevy::render::diagnostic::DiagnosticsRecorder>>,
    state: DrawState<'w>,
    views: Query<
        'w,
        's,
        &'static ExtractedView,
        (Without<TemporalJitter>, Without<MainPassResolutionOverride>),
    >,
    table: Res<'w, CharacterTable>,
    skinning: Res<'w, SkinningScratch>,
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    cache: Res<'w, PipelineCache>,
    pending: ResMut<'w, PendingCommandBuffers>,
}

pub(super) fn dispatch(
    adapter: Res<RenderAdapterInfo>,
    mut groups: ResMut<DrawGroups>,
    mut hybrid: ResMut<Hybrid>,
    mut inputs: Inputs,
    request: Res<crate::VoxelRenderPreferences>,
    mut last: Local<Option<&'static str>>,
) {
    // Never reuse another frame's lookup or a remap from a previous camera.
    groups.compact = None;
    groups.by_draw.clear();
    let result = if inputs
        .standard
        .requested
        .is_some_and(|id| !inputs.standard.owns(id))
    {
        Some("Standard contours unavailable or pending")
    } else if hybrid.kernels.is_none() {
        Some("requires Vulkan or DX12 with sufficient storage and compute limits")
    } else {
        try_dispatch(&mut groups, &mut hybrid, &mut inputs)
    };
    if result != *last {
        if let Some(reason) = result {
            info!("Voxel compaction unavailable: {reason}");
        } else {
            info!(
                "Voxel compaction active (compute-indirect, {:?} 4x MSAA)",
                adapter.backend
            );
        }
        *last = result;
    }
    if result.is_some() {
        hybrid.live.invalidate();
        groups.by_draw.clear();
        // Only interactive views may upload unfiltered commands during a bypass.
        if request.fallback() == crate::VoxelFallback::Allow {
            groups.upload(&inputs.device, &inputs.queue);
        }
    }
}

fn compaction_key(groups: &DrawGroups) -> Result<super::DrawKey, &'static str> {
    if groups.support == crate::VoxelIndirectSupport::DirectOnly {
        return Err("indirect drawing unavailable");
    }
    let key = groups.runs.first().ok_or("no eligible indirect draws")?.key;
    if groups
        .runs
        .iter()
        .any(|r| r.key.view != key.view || r.key.pipeline != key.pipeline)
    {
        return Err("multiple indirect views or pipelines");
    }
    Ok(key)
}

fn try_dispatch(
    groups: &mut DrawGroups,
    hybrid: &mut Hybrid,
    inputs: &mut Inputs,
) -> Option<&'static str> {
    let Inputs {
        recorder,
        state,
        views,
        table,
        skinning,
        device,
        queue,
        cache,
        pending,
        standard,
    } = inputs;
    let key = match compaction_key(groups) {
        Ok(key) => key,
        Err(reason) => return Some(reason),
    };
    let Ok(view) = views.get(key.view) else {
        return Some("unsupported view configuration");
    };
    if view.clip_from_world.is_some() || !supported_projection(view.clip_from_view, view.viewport) {
        return Some("unsupported projection or viewport");
    }
    let Some(base) = state.posed_id(key.pipeline) else {
        return Some("posed pipeline pending");
    };
    let Some(pipeline) = hybrid.variant(cache, base) else {
        return Some("4x MSAA pipeline unavailable or pending");
    };
    let Some((centres, ranges)) = skinning.posed_centres() else {
        return Some("posed centres pending");
    };
    let Some(rows) = table.row_buffer() else {
        return Some("character table pending");
    };
    let limits = device.limits();
    let Some((capacity, words)) = plan(
        &mut hybrid.jobs,
        view.viewport.zw(),
        &groups.members,
        ranges,
        &limits,
    ) else {
        return Some("invalid or oversized view or point ranges");
    };
    if groups.index_runs(limits.max_buffer_size).is_none() {
        return Some("invalid indirect runs");
    }
    let recorder = recorder.as_deref().filter(|_| hybrid.sweep.is_some());
    #[cfg(feature = "visibility-probe")]
    let words = if let Some(sweep) = hybrid.sweep {
        let Some(total) = sweep.scratch_words(words, &limits) else {
            return Some("counter buffer too large");
        };
        total
    } else {
        words
    };
    hybrid.prepare_buffers(device, queue, capacity, words);
    let (Some(scratch), Some(compact), Some((visible, scan))) =
        (&hybrid.scratch, &hybrid.buffers, &hybrid.kernels)
    else {
        return Some("resources unavailable");
    };
    // Standard draws the body only. Keep the readback contract with the
    // selected scan because the view may change before the copy completes.
    let (scan, layers) = hybrid
        .main_scan
        .as_ref()
        .filter(|_| standard.owns(key.view))
        .map_or((scan, 2), |main| (main, 1));
    let mut enc = visibility::Dispatch {
        device,
        view,
        rows,
        centres,
        scratch,
        compact,
    }
    .record_compacted(visible, scan, &hybrid.jobs, recorder);
    #[cfg(feature = "visibility-probe")]
    if let Some(sweep) = hybrid.sweep {
        sweep.record_work(recorder, &mut enc, scratch);
    }
    hybrid.live.sample(
        view,
        &groups.members,
        layers,
        device,
        &mut enc,
        &compact.commands,
    );
    pending.push_encoder(enc, "voxel visibility and compaction");
    groups.compact = Some(Ready {
        pipeline,
        rows: hybrid.bind_rows(device, cache, rows, &compact.remap),
        commands: compact.commands.clone(),
    });
    None
}

#[test]
fn surface_pages_budget_one_maximum_and_separate_commands() {
    let members = [31, 33, 64]
        .into_iter()
        .enumerate()
        .map(|(slot, count)| Member {
            main: Entity::from_bits(1).into(),
            slot: u32::try_from(slot).unwrap(),
            index_count: count * 6,
        })
        .collect::<Vec<_>>();
    let budget = |size, pages: &[Vec<usize>], limit| {
        surface_budget(
            size,
            &members,
            pages,
            &[0..31, 31..64, 64..128],
            &WgpuLimits {
                max_buffer_size: limit,
                ..default()
            },
        )
    };
    let pages = [vec![0, 1], vec![2]];
    let size = UVec2::new(8, 4);
    // 128 depth words plus max(1+2, 2) mask words. Remaps use the
    // original centre offsets. Reversing pages must give the same budget.
    let expected = Some((524, 4 * (64 + 128 + 30)));
    assert_eq!(budget(size, &pages, 524), expected);
    assert_eq!(budget(size, &[vec![2], vec![0, 1]], 524), expected);
    assert_eq!(budget(size, &pages, 523), None);
    assert_eq!(budget(size * 2, &pages, 524), None);
    assert_eq!(budget(size, &[vec![3]], 524), None);
    assert_eq!(budget(size, &[], 524), None);
}

#[test]
fn point_masks_follow_draw_order_and_rebuild_after_a_shrink() {
    let member = |slot, points: u32| Member {
        main: Entity::from_bits(1).into(),
        slot,
        index_count: points * 6,
    };
    let mut jobs = Vec::new();
    let spans = [0..31, 0..0, 31..64];
    let size = UVec2::new(8, 4);
    assert_eq!(
        plan(
            &mut jobs,
            size,
            &[member(2, 33), member(0, 31)],
            &spans,
            &WgpuLimits::default()
        ),
        Some((64, 131))
    );
    assert_eq!((jobs[0].centre_start, jobs[0].mask_start), (31, 128));
    assert_eq!((jobs[1].centre_start, jobs[1].mask_start), (0, 130));
    assert_eq!(
        plan(
            &mut jobs,
            size,
            &[member(0, 31)],
            &spans,
            &WgpuLimits::default()
        ),
        Some((31, 129))
    );
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].mask_start, 128);
}

#[test]
fn compaction_requires_a_validated_backend_and_sufficient_limits() {
    let limits = WgpuLimits {
        max_storage_buffers_per_shader_stage: 6,
        max_compute_workgroup_storage_size: 512,
        ..default()
    };
    for backend in [Backends::VULKAN, Backends::DX12] {
        assert!(supports_compaction(backend, &limits));
        let mut insufficient = limits.clone();
        insufficient.max_storage_buffers_per_shader_stage = 5;
        assert!(!supports_compaction(backend, &insufficient));
        let mut insufficient = limits.clone();
        insufficient.max_compute_workgroup_storage_size = 511;
        assert!(!supports_compaction(backend, &insufficient));
    }
    for backend in [Backends::GL, Backends::METAL, Backends::empty()] {
        assert!(!supports_compaction(backend, &limits));
    }
}

#[test]
fn unsupported_camera_mappings_bypass_compaction() {
    use bevy::camera::CameraProjection;
    let projection = PerspectiveProjection::default().get_clip_from_view();
    let full = UVec4::new(0, 0, 1920, 1080);
    assert!(supported_projection(projection, full));
    assert!(!supported_projection(projection, full.with_x(1)));
    assert!(!supported_projection(Mat4::IDENTITY, full));
    assert!(!supported_projection(Mat4::NAN, full));
}

#[test]
fn invalid_jobs_and_capacity_limits_bypass_compaction() {
    let member = Member {
        main: Entity::from_bits(1).into(),
        slot: 0,
        index_count: 6,
    };
    let fits = |size, count, limits| {
        plan(
            &mut Vec::new(),
            size,
            std::slice::from_ref(&member),
            &[0..count, 0..0],
            &limits,
        )
        .is_some()
    };
    let size = UVec2::new(800, 600);
    assert!(fits(size, 1, WgpuLimits::default()));
    assert!(!fits(size, 2, WgpuLimits::default()));
    assert!(!fits(UVec2::ZERO, 1, WgpuLimits::default()));
    assert!(!fits(UVec2::splat(u32::MAX), 1, WgpuLimits::default()));
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 800 * 600 * 16,
        ..default()
    };
    assert!(!fits(size, 1, limits));
    let limits = WgpuLimits {
        max_compute_workgroups_per_dimension: 1,
        ..default()
    };
    assert!(!fits(size, 1, limits));
}
