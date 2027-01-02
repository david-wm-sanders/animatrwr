//! Compare visible members with commands actually recorded for each camera.
use super::BillboardDraw;
use crate::{
    VoxelFallback, VoxelIndirectSupport, VoxelPath, VoxelRenderIssue, VoxelRenderPreferences,
};
use bevy::{
    ecs::entity::EntityHashMap,
    prelude::*,
    render::{
        ExtractSchedule, GpuResourceAppExt, MainWorld, Render, RenderSystems,
        renderer::RenderDevice,
        sync_world::MainEntity,
        view::{NoIndirectDrawing, RenderVisibleEntities},
    },
};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// Skinning work for the whole visible union, shared across views.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoxelSkinningWork {
    /// No prepared compute output.
    #[default]
    None,
    /// Number of compute batches issued.
    Dispatched(usize),
    /// The last complete output was still valid.
    Reused,
}

/// One completed render frame for a camera. Counts describe submitted commands, not presentation.
#[derive(Clone, Copy, Debug)]
pub struct VoxelViewReport {
    /// Main-world camera.
    pub camera: Entity,
    /// Render device generation.
    pub generation: u64,
    /// Frame number within this device generation.
    pub frame: u64,
    /// Original request.
    pub requested: VoxelPath,
    /// Best available path given build, device and camera restrictions.
    pub available: Option<VoxelPath>,
    /// Whether CPU-counted indirect runs can be native.
    pub indirect_support: VoxelIndirectSupport,
    /// Visible billboards after fully hidden proximity draws are removed.
    pub expected: usize,
    /// Vertex-skinned direct draws.
    pub vertex: u32,
    /// Compute-skinned direct draws.
    pub compute: u32,
    /// Indirect members. For GPU counts this is the CPU visibility reference
    /// for the submitted view, never a synchronous GPU readback.
    pub indirect: u32,
    /// Indirect members drawn with the per-point remap on this camera.
    pub compacted: u32,
    /// Voxel geometry draw calls, excluding fullscreen composition.
    pub calls: u32,
    /// Frame-wide compute work.
    pub work: VoxelSkinningWork,
    /// Cause of any deviation from the request.
    pub issue: Option<VoxelRenderIssue>,
}

impl VoxelViewReport {
    /// Only a complete nonempty view can establish a single path.
    pub fn active(&self) -> Option<VoxelPath> {
        if self.expected == 0 || self.submitted() != self.expected {
            return None;
        }
        match (self.vertex, self.compute, self.indirect) {
            (_, 0, 0) => Some(VoxelPath::VertexDirect),
            (0, _, 0) => Some(VoxelPath::ComputeDirect),
            (0, 0, _) if self.available == Some(VoxelPath::GpuIndirect) => {
                Some(VoxelPath::GpuIndirect)
            }
            (0, 0, _) => Some(VoxelPath::ComputeIndirect),
            _ => None,
        }
    }

    /// Logical draws including every indirect member.
    pub fn submitted(&self) -> usize {
        self.vertex as usize + self.compute as usize + self.indirect as usize
    }

    /// Whether every visible character used the requested path.
    pub fn matches_request(&self) -> bool {
        self.active() == Some(self.requested)
    }

    /// An indirect view drew at least one fading surface separately.
    /// Only the opaque members of this view participate in visibility compaction.
    pub fn has_indirect_fade(&self) -> bool {
        self.requested == VoxelPath::ComputeIndirect
            && self.compute > 0
            && self.vertex == 0
            && self.submitted() == self.expected
            // Counts::finish flags direct draws outside the private surface pass.
            && self.issue.is_none()
    }
}

/// Completed camera reports from the previous render schedule.
#[derive(Resource, Default)]
pub struct VoxelRenderStatus(
    Vec<VoxelViewReport>,
    Vec<Entity>,
    Vec<super::raster::VoxelRasterReport>,
);

impl VoxelRenderStatus {
    /// Whether hardware Standard contours reached this camera last frame.
    pub fn standard(&self, camera: Entity) -> bool {
        self.1.contains(&camera)
    }
    /// Outcome of the previous frame's explicit Standard camera request.
    pub fn raster(&self, camera: Entity) -> Option<&super::raster::VoxelRasterReport> {
        self.2.iter().find(|v| v.camera == camera)
    }
    /// Find the last report for this main-world camera.
    pub fn view(&self, camera: Entity) -> Option<&VoxelViewReport> {
        self.0.iter().find(|r| r.camera == camera)
    }
    /// All views, including those with no visible billboards.
    pub fn views(&self) -> &[VoxelViewReport] {
        &self.0
    }
}

/// Order render extraction consumers after publication of the previous frame.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct VoxelStatusPublished;

#[derive(Clone, Copy)]
struct Capabilities {
    vertex: bool,
    compute: bool,
    indirect: VoxelIndirectSupport,
}

impl Capabilities {
    fn resolve(
        self,
        request: VoxelPath,
        disabled: bool,
    ) -> (Option<VoxelPath>, Option<VoxelRenderIssue>) {
        use VoxelPath::{ComputeDirect, ComputeIndirect, VertexDirect};
        use VoxelRenderIssue::{
            ComputeLimits, IndirectUnsupported, VertexStorage, ViewRestriction,
        };
        if !self.vertex {
            return (None, Some(VertexStorage));
        }
        if request == VertexDirect {
            return (Some(request), None);
        }
        if !self.compute {
            return (Some(VertexDirect), Some(ComputeLimits));
        }
        if matches!(request, ComputeIndirect | VoxelPath::GpuIndirect) {
            if disabled {
                return (Some(ComputeDirect), Some(ViewRestriction));
            }
            if self.indirect == VoxelIndirectSupport::DirectOnly {
                return (Some(ComputeDirect), Some(IndirectUnsupported));
            }
            if request == VoxelPath::GpuIndirect && self.indirect != VoxelIndirectSupport::Native {
                return (
                    Some(ComputeDirect),
                    Some(VoxelRenderIssue::IndirectCountUnsupported),
                );
            }
        }
        (Some(request), None)
    }
}

pub(super) struct Counts {
    report: VoxelViewReport,
    strict: bool,
    vertex: AtomicU32,
    compute: AtomicU32,
    indirect: AtomicU32,
    compacted: AtomicU32,
    calls: AtomicU32,
}

impl Counts {
    pub(super) fn indirect(&self) -> bool {
        self.report.available == Some(VoxelPath::ComputeIndirect)
    }
    pub(super) fn gpu(&self) -> bool {
        self.report.available == Some(VoxelPath::GpuIndirect)
    }
    pub(super) fn record_compacted(&self, members: u32) {
        self.compacted.fetch_add(members, Relaxed);
    }
    pub(super) fn record_gpu(&self, calls: u32) {
        // One trigger commits every group for the view. Validate actual counts
        // separately with the diagnostic reader, outside timed frames.
        self.indirect.store(
            u32::try_from(self.report.expected).unwrap_or(u32::MAX),
            Relaxed,
        );
        self.calls.fetch_add(calls, Relaxed);
    }
    pub(super) fn permits(&self, path: VoxelPath) -> bool {
        !self.strict || path == self.report.requested
    }
    pub(super) fn record(&self, path: VoxelPath, n: u32) {
        match path {
            VoxelPath::VertexDirect => &self.vertex,
            VoxelPath::ComputeDirect => &self.compute,
            VoxelPath::ComputeIndirect | VoxelPath::GpuIndirect => &self.indirect,
        }
        .fetch_add(n, Relaxed);
        self.calls.fetch_add(1, Relaxed);
    }
    fn finish(
        &self,
        work: VoxelSkinningWork,
        issue: Option<VoxelRenderIssue>,
        hidden: usize,
        private: usize,
    ) -> VoxelViewReport {
        let mut r = self.report;
        r.expected = r.expected.saturating_sub(hidden);
        r.work = work;
        r.vertex = self.vertex.load(Relaxed);
        r.compute = self.compute.load(Relaxed);
        r.indirect = self.indirect.load(Relaxed);
        r.compacted = self.compacted.load(Relaxed);
        r.calls = self.calls.load(Relaxed);
        // An intentional camera fade uses compute/direct for its private
        // surface even if every opaque draw uses indirect submission.
        let intentional = r.compute as usize == private && r.has_indirect_fade();
        if !intentional && r.expected > 0 && !r.matches_request() && r.issue.is_none() {
            r.issue = Some(issue.unwrap_or_else(|| match r.active() {
                None if r.submitted() == 0 => VoxelRenderIssue::Pending,
                None if r.submitted() != r.expected => VoxelRenderIssue::Incomplete,
                None => VoxelRenderIssue::Mixed,
                Some(VoxelPath::ComputeDirect) => VoxelRenderIssue::Arguments,
                _ => VoxelRenderIssue::Pending,
            }));
        }
        r
    }
}

#[derive(Resource)]
pub(super) struct Audit {
    generation: u64,
    frame: u64,
    device: Capabilities,
    views: EntityHashMap<Counts>,
}

impl Audit {
    pub(super) fn indirect_support(&self) -> VoxelIndirectSupport {
        self.device.indirect
    }

    pub(super) fn view(&self, entity: Entity) -> Option<&Counts> {
        self.views.get(&entity)
    }
}

impl FromWorld for Audit {
    fn from_world(world: &mut World) -> Self {
        static GENERATION: AtomicU64 = AtomicU64::new(1);
        let device = world.resource::<RenderDevice>();
        let (compute, indirect) = (
            super::skinning::device_limit(world) > 0,
            VoxelIndirectSupport::detect(
                world
                    .resource::<bevy::render::renderer::RenderAdapter>()
                    .get_downlevel_capabilities()
                    .flags,
                device.features(),
            ),
        );
        Self {
            generation: GENERATION.fetch_add(1, Relaxed),
            frame: 0,
            device: Capabilities {
                vertex: super::instances::capacity(device) > 0,
                compute,
                indirect,
            },
            views: default(),
        }
    }
}

fn begin(
    mut audit: ResMut<Audit>,
    request: Res<VoxelRenderPreferences>,
    views: Query<(
        Entity,
        &MainEntity,
        &RenderVisibleEntities,
        Has<NoIndirectDrawing>,
    )>,
) {
    audit.frame += 1;
    audit.views.clear();
    for (entity, camera, visible, disabled) in &views {
        let expected = visible.get::<BillboardDraw>().map_or(0, |v| {
            v.entities_cpu_culling.len() + v.entities_gpu_culling.len()
        });
        let (available, issue) = audit.device.resolve(request.path(), disabled);
        let report = VoxelViewReport {
            camera: camera.id(),
            generation: audit.generation,
            frame: audit.frame,
            requested: request.path(),
            available,
            indirect_support: if disabled {
                VoxelIndirectSupport::DirectOnly
            } else {
                audit.device.indirect
            },
            expected,
            vertex: 0,
            compute: 0,
            indirect: 0,
            compacted: 0,
            calls: 0,
            work: default(),
            issue,
        };
        audit.views.insert(
            entity,
            Counts {
                report,
                strict: request.fallback() == VoxelFallback::RequireRequested,
                vertex: default(),
                compute: default(),
                indirect: default(),
                compacted: default(),
                calls: default(),
            },
        );
    }
}

fn publish(
    #[cfg(feature = "static-cloud")] statics: Option<Res<super::static_draw::Bindings>>,
    standard: Option<Res<super::indirect::standard::Standard>>,
    raster: Option<Res<super::raster::Views>>,
    mut main: ResMut<MainWorld>,
    audit: Option<Res<Audit>>,
    surfaces: Option<Res<super::surface::Surfaces>>,
    prepared: Option<Res<super::skinning::Prepared>>,
) {
    let mut status = main.resource_mut::<VoxelRenderStatus>();
    status.2.clear();
    status.1.clear();
    let Some(audit) = audit else {
        status.0.clear();
        return;
    };
    let (work, issue) = prepared
        .as_deref()
        .map_or((VoxelSkinningWork::None, None), |p| (p.work, p.issue));
    // Reuse the vector while comparing each report with the same camera last frame.
    let reports = audit.views.iter().map(|(&camera, counts)| {
        let (hidden, private) = surfaces.as_ref().map_or((0, 0), |s| s.routes(camera));
        #[cfg(feature = "static-cloud")]
        let issue = statics
            .as_ref()
            .and_then(|s| s.blocked.get(&camera))
            .copied()
            .or(issue);
        (camera, counts.finish(work, issue, hidden, private))
    });
    for (index, (id, report)) in reports.enumerate() {
        if standard.as_ref().is_some_and(|s| s.presented(id)) {
            status.1.push(report.camera);
        }
        let report = if let Some(result) = raster.as_ref().and_then(|v| v.report(id, &report)) {
            status.2.push(result);
            if result.matches_request() {
                VoxelViewReport {
                    expected: 0,
                    issue: None,
                    ..report
                }
            } else {
                report
            }
        } else {
            report
        };
        if let Some(offset) = status.0[index..]
            .iter()
            .position(|r| r.camera == report.camera)
        {
            status.0.swap(index, index + offset);
        }
        if let Some(last) = status.0.get_mut(index) {
            if (last.camera, last.generation, last.active(), last.issue)
                != (
                    report.camera,
                    report.generation,
                    report.active(),
                    report.issue,
                )
            {
                debug!("Voxel path changed: {report:?}");
            }
            *last = report;
        } else {
            debug!("Initial voxel path: {report:?}");
            status.0.push(report);
        }
    }
    status.0.truncate(audit.views.len());
}

pub(super) fn register(app: &mut SubApp, preferences: VoxelRenderPreferences) {
    app.insert_resource(preferences)
        .init_gpu_resource::<Audit>()
        .add_systems(Render, begin.in_set(RenderSystems::PrepareBindGroups))
        .add_systems(ExtractSchedule, publish.in_set(VoxelStatusPublished));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a graphics adapter"]
    fn replacement_device_starts_with_a_fresh_report_generation() {
        use crate::point_pool::tests::new_device;
        use bevy::render::init_gpu_resource;

        let mut world = World::new();
        let mut generation = 0;
        for _ in 0..2 {
            let gpu = new_device();
            world.insert_resource(gpu.0);
            world.insert_resource(gpu.3);
            init_gpu_resource::<Audit>(&mut world);
            let mut audit = world.resource_mut::<Audit>();
            assert!(audit.generation > generation);
            assert_eq!(audit.frame, 0);
            assert!(audit.views.is_empty());
            generation = audit.generation;
            audit.frame = 17;
        }
    }

    #[test]
    fn capabilities_never_promote_a_request() {
        let mut c = Capabilities {
            vertex: false,
            compute: false,
            indirect: VoxelIndirectSupport::DirectOnly,
        };
        assert_eq!(
            c.resolve(VoxelPath::VertexDirect, false),
            (None, Some(VoxelRenderIssue::VertexStorage))
        );
        c.vertex = true;
        assert_eq!(
            c.resolve(VoxelPath::ComputeIndirect, false),
            (
                Some(VoxelPath::VertexDirect),
                Some(VoxelRenderIssue::ComputeLimits)
            )
        );
        c.compute = true;
        assert_eq!(
            c.resolve(VoxelPath::ComputeIndirect, false),
            (
                Some(VoxelPath::ComputeDirect),
                Some(VoxelRenderIssue::IndirectUnsupported)
            )
        );
        c.indirect = VoxelIndirectSupport::MayEmulate;
        assert_eq!(
            c.resolve(VoxelPath::GpuIndirect, false),
            (
                Some(VoxelPath::ComputeDirect),
                Some(VoxelRenderIssue::IndirectCountUnsupported)
            )
        );
        assert_eq!(
            c.resolve(VoxelPath::ComputeIndirect, false).0,
            Some(VoxelPath::ComputeIndirect)
        );
        c.indirect = VoxelIndirectSupport::Native;
        assert_eq!(
            c.resolve(VoxelPath::GpuIndirect, false),
            (Some(VoxelPath::GpuIndirect), None)
        );
        assert_eq!(
            c.resolve(VoxelPath::GpuIndirect, true),
            (
                Some(VoxelPath::ComputeDirect),
                Some(VoxelRenderIssue::ViewRestriction)
            )
        );
        assert_eq!(
            c.resolve(VoxelPath::ComputeIndirect, true).0,
            Some(VoxelPath::ComputeDirect)
        );
        assert_eq!(
            c.resolve(VoxelPath::VertexDirect, false).0,
            Some(VoxelPath::VertexDirect)
        );
    }
}
