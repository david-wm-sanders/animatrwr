//! Borrowed inputs for one extraction. The caller keys the row by render
//! entity and keeps the main-world identity for stable per-view ordering.
//! Bevy already supplies visibility from the child's padded `Aabb`. Frozen
//! captures can opt out of frustum culling and have no such component.
use crate::{BillboardBuffers, pack_color};
use crate::{SkinnedUniforms, VoxelPoint8, pool::Lease};
use bevy::{
    math::{Affine3, Affine3Ext},
    render::render_resource::ShaderType,
};
use bevy::{
    prelude::*,
    render::storage::{ShaderBuffer, ShaderBufferData},
};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CloudInputError {
    #[error("Missing point page")]
    MissingPoints,
    #[error("Point page cannot hold the allocated point range")]
    InvalidRange,
    #[error("Missing pose page")]
    MissingPoses,
    #[error("Expected aligned Matrix17 rows within the pose buffer capacity")]
    InvalidPoseLayout,
    #[error("Pose slot {slot} lies outside the {rows} initialised rows")]
    InvalidSlot { slot: u16, rows: usize },
    #[error("Non-finite cloud transform")]
    InvalidTransform,
    #[error("Invalid billboard dimensions")]
    InvalidAppearance,
}

/// The allocation already identifies a typed page, range and revision.
/// Retaining those resources beyond extraction is a separate responsibility.
pub struct CloudInput<'a, P = VoxelPoint8> {
    pub context: DrawContext,
    pub points: &'a Lease<P>,
    pub deformation: CloudDeformation<'a>,
    pub world_from_local: &'a GlobalTransform,
    /// Resolved appearance, including live overrides or a frozen capture style.
    pub appearance: &'a SkinnedUniforms,
}

pub enum CloudDeformation<'a> {
    Static,
    Matrix17 {
        page: &'a Handle<ShaderBuffer>,
        slot: u16,
    },
}

/// Own the range itself. A page handle alone would allow the pool to reuse
/// its offset while an extracted draw still reads the previous contents.
pub enum RetainedCloud {
    Static(Lease<VoxelPoint8>),
    Matrix17(BillboardBuffers),
}

#[derive(Debug, thiserror::Error)]
#[error("The animated billboard pipeline cannot bind a static cloud of {0} points")]
pub struct UnsupportedStaticCloud(pub usize);

impl TryFrom<RetainedCloud> for BillboardBuffers {
    type Error = UnsupportedStaticCloud;

    fn try_from(cloud: RetainedCloud) -> Result<Self, Self::Error> {
        match cloud {
            RetainedCloud::Matrix17(buffers) => Ok(buffers),
            RetainedCloud::Static(points) => Err(UnsupportedStaticCloud(points.point_count())),
        }
    }
}

impl CloudInput<'_> {
    /// Keep only the resources selected by this draw. The local pose slot
    /// and appearance are already encoded in the instance row.
    pub fn retain(&self) -> RetainedCloud {
        let points = self.points.clone();
        match self.deformation {
            CloudDeformation::Static => RetainedCloud::Static(points),
            CloudDeformation::Matrix17 { page, .. } => RetainedCloud::Matrix17(BillboardBuffers {
                points,
                poses: page.clone(),
            }),
        }
    }
}

impl<P: bytemuck::Pod> CloudInput<'_, P> {
    /// Only the local slot goes into the row. The batch must still select
    /// the matching shader and page, even when the slot bits are all zero.
    pub fn gpu_row(
        &self,
        pages: &Assets<ShaderBuffer>,
    ) -> Result<GpuCloudInstance, CloudInputError> {
        use CloudInputError as Error;

        // The pool checked the range at allocation. A host can still remove or
        // resize its page. Only consult metadata here, never scan the points.
        let page = pages.get(self.points.id()).ok_or(Error::MissingPoints)?;
        let stride = size_of::<P>() as u64;
        if stride == 0 {
            return Err(Error::InvalidRange);
        }
        let end = u64::from(self.points.point_offset()) + self.points.point_count() as u64;
        if !page.buffer_size().is_multiple_of(stride) || end > page.buffer_size() / stride {
            return Err(Error::InvalidRange);
        }
        if !self.world_from_local.affine().is_finite() {
            return Err(Error::InvalidTransform);
        }
        let slot = match self.deformation {
            CloudDeformation::Static => 0,
            CloudDeformation::Matrix17 { page, slot } => {
                let buffer = pages.get(page).ok_or(Error::MissingPoses)?;
                let ShaderBufferData::Initialized { data, buffer_size } = &buffer.data else {
                    return Err(Error::InvalidPoseLayout);
                };
                // The live table reserves spare rows. Only its initialised prefix
                // can be selected. A malformed cast must not panic in extraction.
                let poses = bytemuck::try_cast_slice::<u8, Pose>(data.as_slice())
                    .map_err(|_| Error::InvalidPoseLayout)?;
                if !buffer_size.is_multiple_of(size_of::<Pose>() as u64)
                    || data.len() as u64 > *buffer_size
                {
                    return Err(Error::InvalidPoseLayout);
                }
                if usize::from(slot) >= poses.len() {
                    return Err(Error::InvalidSlot {
                        slot,
                        rows: poses.len(),
                    });
                }
                u32::from(slot)
            }
        };
        GpuCloudInstance::new(
            self.world_from_local,
            slot,
            self.points.point_offset(),
            self.appearance,
        )
        .ok_or(Error::InvalidAppearance)
    }
}

pub const POSE_SLOT_MASK: u32 = crate::poses::MAX_POSE_SLOTS - 1;
pub const FLAG_BONE_COLOR: u32 = 1 << 16;
const BIAS_SHIFT: u32 = 17;

/// Group 2 mirrors `GpuCloudInstance` in `skinned_billboard.wesl` and describes both layers.
#[repr(C)]
#[derive(Clone, Copy, Default, ShaderType, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuCloudInstance {
    // First three rows of the affine transform, including translation.
    pub world_from_local: [Vec4; 3],
    pub packed_outline_color: u32,
    pub packed_pose_palette_bias: u32,
    pub point_offset: u32,
    pub packed_widths: u32,
}

impl GpuCloudInstance {
    pub fn new(
        world: &GlobalTransform,
        slot: u32,
        point_offset: u32,
        appearance: &SkinnedUniforms,
    ) -> Option<Self> {
        // A host can replace MeshTag. Never let an invalid row spill into the palette bit.
        if slot > POSE_SLOT_MASK {
            return None;
        }
        let dimensions = appearance.dimensions().ok()?;
        let palette = if appearance.bone_color_mode == 0 {
            0
        } else {
            FLAG_BONE_COLOR
        };
        let bias = u32::from(dimensions.bias.to_bits()) << BIAS_SHIFT;
        Some(Self {
            world_from_local: Affine3::from(world.affine()).to_transpose(),
            packed_outline_color: pack_color(appearance.outline_color.to_array()),
            packed_pose_palette_bias: slot | palette | bias,
            point_offset,
            packed_widths: dimensions.packed_widths(),
        })
    }
}

/// The packed billboard path currently consumes the compact matrix page.
pub type Pose = [Mat4; 17];
#[derive(Component, Clone, Copy)]
pub struct CloudOwner(#[entities] pub Entity);
#[derive(Clone, Copy)]
pub struct DrawContext {
    pub owner: Entity,
    pub bounds: Option<bevy::camera::primitives::Aabb>,
    pub effect: Option<PointEffect>,
}
impl DrawContext {
    pub fn new(
        entity: Entity,
        owner: Option<&CloudOwner>,
        bounds: Option<&bevy::camera::primitives::Aabb>,
        effect: Option<&PointEffect>,
    ) -> Self {
        Self {
            owner: owner.map_or(entity, |root| root.0),
            bounds: bounds.copied(),
            effect: effect.copied(),
        }
    }
}
#[derive(Component, Clone, Copy, PartialEq)]
pub struct PointEffect {
    pub tint: Vec3,
    // Fully visible at and below x, invisible at and above y.
    pub band: Option<Vec2>,
}

impl Default for PointEffect {
    fn default() -> Self {
        Self {
            tint: Vec3::ONE,
            band: None,
        }
    }
}
