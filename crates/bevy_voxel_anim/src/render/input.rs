//! Borrowed inputs for one extraction. The caller keys the row by render
//! entity and keeps the main-world identity for stable per-view ordering.
//! Bevy already supplies visibility from the child's padded `Aabb`. Frozen
//! captures can opt out of frustum culling and have no such component.
use super::{BillboardBuffers, GpuCloudInstance};
use crate::{SkinnedUniforms, point_buffer::VoxelPoint8, point_pool::Lease, poses::Pose};
use bevy::{
    prelude::*,
    render::storage::{ShaderBuffer, ShaderBufferData},
};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(super) enum CloudInputError {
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
pub(super) struct CloudInput<'a, P = VoxelPoint8> {
    pub points: &'a Lease<P>,
    pub deformation: CloudDeformation<'a>,
    pub world_from_local: &'a GlobalTransform,
    /// Resolved appearance, including live overrides or a frozen capture style.
    pub appearance: &'a SkinnedUniforms,
}

pub(super) enum CloudDeformation<'a> {
    #[cfg_attr(
        not(any(test, feature = "static-cloud")),
        expect(dead_code, reason = "Static clouds are supplied by the opt-in fixture")
    )]
    Static,
    Matrix17 {
        page: &'a Handle<ShaderBuffer>,
        slot: u16,
    },
}

/// Own the range itself. A page handle alone would allow the pool to reuse
/// its offset while an extracted draw still reads the previous contents.
pub(super) enum RetainedCloud {
    Static(Lease<VoxelPoint8>),
    Matrix17(BillboardBuffers),
}

#[derive(Debug, thiserror::Error)]
#[error("The animated billboard pipeline cannot bind a static cloud of {0} points")]
pub(super) struct UnsupportedStaticCloud(usize);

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::{PointPool, tests::point};

    #[test]
    fn binding_checks_distinguish_capacity_from_initialised_rows() {
        use CloudInputError as Error;
        let mut pages = Assets::default();
        let mut pool = PointPool::default();
        let _first = pool.allocate(&[point(0)], &mut pages).unwrap();
        let points = pool.allocate(&[point(1)], &mut pages).unwrap();
        let stride = size_of::<Pose>() as u64;
        let page = pages.add(ShaderBuffer::from(vec![
            [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
        ]));
        let input = CloudInput {
            points: &points,
            deformation: CloudDeformation::Matrix17 {
                page: &page,
                slot: 1,
            },
            world_from_local: &GlobalTransform::IDENTITY,
            appearance: &SkinnedUniforms::default(),
        };
        pages.get_mut(&page).unwrap().resize_buffer(2 * stride);
        assert_eq!(
            input.gpu_row(&pages).err(),
            Some(Error::InvalidSlot { slot: 1, rows: 1 })
        );
        pages.get_mut(&page).unwrap().resize(2 * stride);
        assert!(input.gpu_row(&pages).is_ok());
        pages.get_mut(&page).unwrap().resize_buffer(stride);
        assert_eq!(input.gpu_row(&pages).err(), Some(Error::InvalidPoseLayout));
        pages.get_mut(&page).unwrap().resize(stride + 1);
        assert_eq!(input.gpu_row(&pages).err(), Some(Error::InvalidPoseLayout));
        let fixed = CloudInput {
            deformation: CloudDeformation::Static,
            ..input
        };
        let invalid = CloudInput {
            deformation: CloudDeformation::Static,
            world_from_local: &GlobalTransform::from_translation(Vec3::NAN),
            ..fixed
        };
        assert_eq!(invalid.gpu_row(&pages).err(), Some(Error::InvalidTransform));
        assert!(fixed.gpu_row(&pages).is_ok());
        for bytes in [17, 8] {
            pages.get_mut(points.id()).unwrap().resize(bytes);
            assert_eq!(fixed.gpu_row(&pages).err(), Some(Error::InvalidRange));
        }
        pages.remove(points.id());
        assert_eq!(fixed.gpu_row(&pages).err(), Some(Error::MissingPoints));
    }

    #[test]
    fn static_and_pose_zero_share_geometry_but_have_distinct_bindings() {
        let mut pool = PointPool::default();
        let mut pages = Assets::default();
        let _first = pool.allocate(&[point(0)], &mut pages).unwrap();
        let points = pool.allocate(&[point(1), point(2)], &mut pages).unwrap();
        let page = pages.add(ShaderBuffer::from(vec![
            [Mat4::IDENTITY;
                bevy_rwr_assets::MAX_BONES];
            2
        ]));
        let world = GlobalTransform::from_translation(Vec3::X);
        let appearance = SkinnedUniforms::default();
        let fixed = CloudInput {
            points: &points,
            deformation: CloudDeformation::Static,
            world_from_local: &world,
            appearance: &appearance,
        };
        let animated = CloudInput {
            deformation: CloudDeformation::Matrix17 {
                page: &page,
                slot: 0,
            },
            ..fixed
        };
        let fixed_row = fixed.gpu_row(&pages).unwrap();
        let animated_row = animated.gpu_row(&pages).unwrap();
        assert_eq!(fixed_row.point_offset, 1);
        assert_eq!(
            bytemuck::bytes_of(&fixed_row),
            bytemuck::bytes_of(&animated_row)
        );
        assert!(matches!(fixed.deformation, CloudDeformation::Static));
        let CloudDeformation::Matrix17 { page: bound, .. } = animated.deformation else {
            panic!("pose zero needs its page");
        };
        assert_eq!(bound.id(), page.id());

        let second = CloudInput {
            deformation: CloudDeformation::Matrix17 {
                page: bound,
                slot: 1,
            },
            ..animated
        };
        let reference =
            GpuCloudInstance::new(&world, 1, points.point_offset(), &appearance).unwrap();
        assert_eq!(
            bytemuck::bytes_of(&second.gpu_row(&pages).unwrap()),
            bytemuck::bytes_of(&reference)
        );
        pages.remove(page.id());
        assert!(matches!(
            animated.gpu_row(&pages),
            Err(CloudInputError::MissingPoses)
        ));
        assert!(fixed.gpu_row(&pages).is_ok());
        assert!(matches!(
            BillboardBuffers::try_from(fixed.retain()),
            Err(UnsupportedStaticCloud(2))
        ));
    }

    #[test]
    fn retained_draws_pin_the_range_until_the_last_consumer_releases_it() {
        let mut pool = PointPool::default();
        let mut pages = Assets::default();
        let points = pool.allocate(&[point(0)], &mut pages).unwrap();
        let original = (points.id(), points.point_offset(), points.revision());
        let page = pages.add(ShaderBuffer::from(vec![
            [Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES],
        ]));
        let pose_id = page.id();
        let input = CloudInput {
            points: &points,
            deformation: CloudDeformation::Matrix17 {
                page: &page,
                slot: 0,
            },
            world_from_local: &GlobalTransform::IDENTITY,
            appearance: &SkinnedUniforms::default(),
        };
        let draw = BillboardBuffers::try_from(input.retain()).unwrap();
        let fixed = CloudInput {
            deformation: CloudDeformation::Static,
            ..input
        }
        .retain();
        drop(points);
        drop(page);
        assert_eq!(draw.poses.id(), pose_id);
        assert!(draw.poses.is_strong());
        assert_eq!(draw.points.revision(), original.2);
        let other = pool.allocate(&[point(1)], &mut pages).unwrap();
        assert_ne!(other.point_offset(), original.1);
        drop(draw);
        let next = pool.allocate(&[point(2)], &mut pages).unwrap();
        assert_ne!(next.point_offset(), original.1);
        drop(fixed);
        let replacement = pool.allocate(&[point(3)], &mut pages).unwrap();
        assert_eq!(replacement.id(), original.0);
        assert_eq!(replacement.point_offset(), original.1);
        assert_ne!(replacement.revision(), original.2);
    }
}
