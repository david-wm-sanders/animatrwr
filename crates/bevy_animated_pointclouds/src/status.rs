use crate::strategy::{VoxelIndirectSupport, VoxelPath, VoxelRenderIssue};
use bevy::prelude::*;
/// Request the Standard compute rasteriser on this perspective HDR
/// camera. Requires 4× MSAA, sampleable depth and a [`VoxelRasterBudget`].
#[derive(Component, Default)]
pub struct VoxelRasterCamera;

/// Aggregate byte allowance for requested views, including shared input
/// pages, target estimates and overlapping replacements. No implicit budget.
#[derive(Resource, Clone, Copy)]
pub struct VoxelRasterBudget(pub u64);

/// Reason a camera request could not produce a complete Standard frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoxelRasterIssue {
    /// Unsupported view, format, projection or surface effect.
    Camera,
    /// Missing GPU capabilities.
    Device,
    /// Requires supported geometry and a compatible deformation for every visible draw.
    Subject,
    /// Invalid viewport or point range.
    Extent,
    /// A binding exceeds the device's limit.
    Binding,
    /// A dispatch exceeds the device's limit.
    Dispatch,
    /// Host allowance missing or exceeded.
    Budget,
    /// Waiting for shaders or resident inputs.
    Pending,
    /// Bevy reported a shader processing or creation error.
    Pipeline,
    /// Submission did not match the selected route.
    Incomplete,
}

/// One explicit camera request. A queued pipeline alone cannot satisfy it.
#[derive(Clone, Copy, Debug)]
pub struct VoxelRasterReport {
    /// Main-world camera.
    pub camera: Entity,
    /// Render device generation.
    pub generation: u64,
    /// Frame within this generation.
    pub frame: u64,
    /// Visible members before route selection.
    pub expected: usize,
    /// Members recorded by the late composite.
    pub composed: u32,
    /// Visible actors excluded by proximity before binning.
    pub hidden: usize,
    /// Actors submitted as independent surfaces, included in composed.
    pub partial: usize,
    /// Members submitted by ordinary draws.
    pub billboards: usize,
    /// Completed ordinary path when the request fell back.
    pub fallback: Option<VoxelPath>,
    /// Reason for fallback or incomplete composition.
    pub issue: Option<VoxelRasterIssue>,
}
impl VoxelRasterReport {
    /// Strict samples require one composite and no duplicate geometry.
    pub fn matches_request(&self) -> bool {
        self.issue.is_none()
            && self.fallback.is_none()
            && (self.expected > 0 || self.hidden > 0)
            && self.partial <= self.expected
            && self.composed as usize == self.expected
            && self.billboards == 0
    }
}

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
pub struct VoxelRenderStatus(Vec<VoxelViewReport>, Vec<Entity>, Vec<VoxelRasterReport>);

impl VoxelRenderStatus {
    #[doc(hidden)]
    pub fn publication(
        &mut self,
    ) -> (
        &mut Vec<VoxelViewReport>,
        &mut Vec<Entity>,
        &mut Vec<VoxelRasterReport>,
    ) {
        (&mut self.0, &mut self.1, &mut self.2)
    }

    /// Whether hardware Standard contours reached this camera last frame.
    pub fn standard(&self, camera: Entity) -> bool {
        self.1.contains(&camera)
    }
    /// Outcome of the previous frame's explicit Standard camera request.
    pub fn raster(&self, camera: Entity) -> Option<&VoxelRasterReport> {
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
