//! Startup requests and concrete billboard paths.
use bevy::prelude::*;

/// Where the bone matrix is applied to a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoxelRenderStrategy {
    /// Transform corners in the vertex shader.
    VertexBillboards,
    /// Compute centres once per changed visible union.
    ComputeBillboards,
}

/// How each view submits its billboard draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoxelSubmission {
    /// One direct draw per character.
    Direct,
    /// CPU-built batches with an explicit command count.
    CpuIndirect,
    /// GPU-compacted batches and GPU-supplied command counts.
    GpuIndirect,
}

/// What to do if the requested path is unavailable.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum VoxelFallback {
    /// Prefer a complete, simpler path while the requested path is unavailable.
    #[default]
    Allow,
    /// Wait for the requested path. The host must check readiness and enforce its deadline.
    RequireRequested,
}

/// A valid combination of skinning and submission.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum VoxelPath {
    /// Vertex skinning, direct indexed draws.
    #[default]
    VertexDirect,
    /// Compute skinning, direct indexed draws.
    ComputeDirect,
    /// Compute skinning, CPU-built indirect draws.
    ComputeIndirect,
    /// Compute skinning and GPU-built, counted multi-draw.
    GpuIndirect,
}

impl core::fmt::Display for VoxelPath {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::VertexDirect => "vertex-direct",
            Self::ComputeDirect => "compute-direct",
            Self::ComputeIndirect => "compute-indirect",
            Self::GpuIndirect => "gpu-indirect",
        })
    }
}

/// Invalid combination of rendering options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("indirect submission requires compute billboards")]
pub struct VoxelPreferenceError;

/// Insert before adding the renderer plugin. Defaults to direct vertex skinning.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct VoxelRenderPreferences {
    path: VoxelPath,
    fallback: VoxelFallback,
    compact: bool,
}

impl VoxelRenderPreferences {
    /// Validate a request independently of the available device.
    ///
    /// # Errors
    /// Vertex skinning cannot use indirect commands.
    pub const fn try_new(
        strategy: VoxelRenderStrategy,
        submission: VoxelSubmission,
        fallback: VoxelFallback,
    ) -> Result<Self, VoxelPreferenceError> {
        use VoxelRenderStrategy::{ComputeBillboards, VertexBillboards};
        use VoxelSubmission::{CpuIndirect, Direct, GpuIndirect};
        let path = match (strategy, submission) {
            (VertexBillboards, Direct) => VoxelPath::VertexDirect,
            (ComputeBillboards, Direct) => VoxelPath::ComputeDirect,
            (ComputeBillboards, CpuIndirect) => VoxelPath::ComputeIndirect,
            (ComputeBillboards, GpuIndirect) => VoxelPath::GpuIndirect,
            (VertexBillboards, CpuIndirect | GpuIndirect) => return Err(VoxelPreferenceError),
        };
        Ok(Self::new(path, fallback))
    }

    /// Request a known valid path.
    pub const fn new(path: VoxelPath, fallback: VoxelFallback) -> Self {
        Self {
            path,
            fallback,
            compact: false,
        }
    }

    /// Try conservative point compaction on a single indirect view. Other
    /// configurations retain ordinary billboards, including direct captures.
    pub const fn compacted() -> Self {
        Self::compacted_with_fallback(VoxelFallback::Allow)
    }

    /// Request conservative compaction with an explicit fallback policy.
    /// Strict callers must wait for a complete compacted view and set a deadline.
    pub const fn compacted_with_fallback(fallback: VoxelFallback) -> Self {
        Self {
            path: VoxelPath::ComputeIndirect,
            fallback,
            compact: true,
        }
    }

    /// Whether the request includes per-voxel compaction within indirect draws.
    pub const fn compacts_voxels(self) -> bool {
        self.compact
    }

    /// Keep snapshot cameras independent of the live view's visibility buffers.
    pub const fn direct_capture(self) -> bool {
        self.compact || self.gpu_visibility()
    }

    /// Experimental GPU visibility, masked skinning and counted indirect draws.
    pub const fn gpu_indirect(fallback: VoxelFallback) -> Self {
        Self::new(VoxelPath::GpuIndirect, fallback)
    }

    /// Whether the GPU visibility mask controls centre generation.
    pub const fn gpu_visibility(self) -> bool {
        matches!(self.path, VoxelPath::GpuIndirect)
    }
    /// Requested path before device and view checks.
    pub const fn path(self) -> VoxelPath {
        self.path
    }
    /// Behaviour when the path is unavailable.
    pub const fn fallback(self) -> VoxelFallback {
        self.fallback
    }
}

/// CPU-counted indirect support, including view restrictions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoxelIndirectSupport {
    /// Indirect execution is unavailable or disabled.
    DirectOnly,
    /// The backend may issue individual indirect calls.
    MayEmulate,
    /// Multi-draw is guaranteed native.
    Native,
}

/// Why a view could not use its requested path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum VoxelRenderIssue {
    /// Missing baseline storage.
    #[error("insufficient vertex storage for billboard rendering")]
    VertexStorage,
    /// The device cannot run the compute kernel.
    #[error("insufficient compute or storage limits")]
    ComputeLimits,
    /// The current scene exceeds the device's limits.
    #[error("visible union exceeds compute capacity")]
    Capacity,
    /// The adapter lacks a required feature.
    #[error("indirect execution or first instance unavailable")]
    IndirectUnsupported,
    /// Device lacks native GPU-counted multi-draw.
    #[error("GPU indirect drawing requires MULTI_DRAW_INDIRECT_COUNT")]
    IndirectCountUnsupported,
    /// Camera opt-out.
    #[error("view disables indirect drawing")]
    ViewRestriction,
    /// GPU pipeline or upload pending.
    #[error("pipeline or bindings pending")]
    Pending,
    /// Missing or incomplete indexed commands.
    #[error("indirect arguments unavailable")]
    Arguments,
    /// Some submitted members used another path.
    #[error("mixed rendering paths")]
    Mixed,
    /// A visible billboard was skipped or counted twice.
    #[error("incomplete billboard submission")]
    Incomplete,
}

use bevy::render::{render_resource::DownlevelFlags, settings::WgpuFeatures};
impl VoxelIndirectSupport {
    pub fn detect(flags: DownlevelFlags, enabled: WgpuFeatures) -> Self {
        // A non-zero first instance selects the instance row and its centre offset.
        if !flags.contains(DownlevelFlags::INDIRECT_EXECUTION)
            || !enabled.contains(WgpuFeatures::INDIRECT_FIRST_INSTANCE)
        {
            Self::DirectOnly
        } else if enabled.contains(WgpuFeatures::MULTI_DRAW_INDIRECT_COUNT) {
            Self::Native
        } else {
            Self::MayEmulate
        }
    }

    #[must_use]
    pub const fn for_view(self, no_indirect: bool) -> Self {
        if no_indirect { Self::DirectOnly } else { self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertex_direct_is_the_default() {
        assert_eq!(
            VoxelRenderPreferences::default().path(),
            VoxelPath::VertexDirect
        );
        assert_eq!(
            VoxelRenderPreferences::try_new(
                VoxelRenderStrategy::VertexBillboards,
                VoxelSubmission::CpuIndirect,
                VoxelFallback::Allow
            ),
            Err(VoxelPreferenceError)
        );
    }
}
