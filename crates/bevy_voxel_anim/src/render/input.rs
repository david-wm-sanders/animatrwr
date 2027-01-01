//! Borrowed inputs for one extraction. The caller keys the row by render
//! entity and keeps the main-world identity for stable per-view ordering.
//! Bevy already supplies visibility from the child's padded `Aabb`. Frozen
//! captures can opt out of frustum culling and have no such component.
use super::GpuCloudInstance;
use crate::{PointAllocation, SkinnedUniforms};
use bevy::{prelude::*, render::storage::ShaderBuffer};

/// The allocation already identifies a `VoxelPoint8` page, range and revision.
/// Retaining those resources beyond extraction is a separate responsibility.
pub(super) struct CloudInput<'a> {
    pub points: &'a PointAllocation,
    pub deformation: CloudDeformation<'a>,
    pub world_from_local: &'a GlobalTransform,
    /// Resolved appearance, including live overrides or a frozen capture style.
    pub appearance: &'a SkinnedUniforms,
}

pub(super) enum CloudDeformation<'a> {
    // Only the fixture has a static source until the renderer supports unposed draws.
    #[cfg(test)]
    Static,
    Matrix17 {
        page: &'a Handle<ShaderBuffer>,
        slot: u16,
    },
}

impl CloudInput<'_> {
    /// Only the local slot goes into the row. The batch must still select
    /// the matching shader and page, even when the slot bits are all zero.
    pub fn gpu_row(&self, pages: &Assets<ShaderBuffer>) -> Option<GpuCloudInstance> {
        let slot = match self.deformation {
            #[cfg(test)]
            CloudDeformation::Static => 0,
            CloudDeformation::Matrix17 { page, slot } => {
                let poses = pages.get(page)?.cast_slice::<crate::poses::Pose>()?;
                poses.get(usize::from(slot))?;
                u32::from(slot)
            }
        };
        GpuCloudInstance::new(
            self.world_from_local,
            slot,
            self.points.point_offset(),
            self.appearance,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::{PointPool, tests::point};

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
        assert!(animated.gpu_row(&pages).is_none());
        assert!(fixed.gpu_row(&pages).is_some());
    }
}
