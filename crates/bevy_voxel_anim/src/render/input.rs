#[cfg(test)]
use bevy::{prelude::*, render::storage::ShaderBuffer};
pub(super) use bevy_animated_pointclouds::draw::{CloudDeformation, CloudInput};
#[cfg(test)]
pub(super) use bevy_animated_pointclouds::{BillboardBuffers, SkinnedUniforms, draw::*};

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
            context: DrawContext::new(Entity::PLACEHOLDER, None, None, None),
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
            context: DrawContext::new(Entity::PLACEHOLDER, None, None, None),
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
            context: DrawContext::new(Entity::PLACEHOLDER, None, None, None),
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
