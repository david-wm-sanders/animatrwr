use bevy::prelude::*;
use bevy_animated_pointclouds::{
    CloudPose, PointCloud, PointCloud3d, SkinnedUniforms, SkinnedVoxels, VoxelPoint8,
};

type Robot = SkinnedVoxels<32>;
pub fn geometry(world: &mut World) -> super::common::Result<Handle<PointCloud<Robot>>> {
    let mut points = Vec::new();
    let mut block = |lo: [i16; 3], hi: [i16; 3], bone: u8, rgb: [u8; 3]| -> super::common::Result {
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    points.push(
                        VoxelPoint8::try_new([x, y, z], bone, [rgb[0], rgb[1], rgb[2], 255])
                            .ok_or("invalid voxel")?,
                    );
                }
            }
        }
        Ok(())
    };
    let blue = [22, 89, 190];
    let gold = [255, 120, 12];
    block([-2, -2, -1], [2, 2, 1], 0, blue)?;
    block([-2, 3, -1], [2, 5, 1], 0, gold)?;
    block([-1, 4, 2], [1, 4, 2], 0, [3, 9, 20])?;
    for x in [-2, 1] {
        block([x, -6, -1], [x + 1, -3, 0], 0, blue)?;
    }
    block([-4, -2, 0], [-3, 1, 0], 0, gold)?;
    block([3, -3, 0], [4, 1, 0], 31, gold)?;
    let cloud = PointCloud::<Robot>::try_new(points.into_boxed_slice())?;
    Ok(world.resource_mut::<Assets<_>>().add(cloud))
}
pub fn pose(angle: f32) -> super::common::Result<CloudPose<32>> {
    let mut joints = [Mat4::IDENTITY; 32];
    let pivot = Vec3::new(3., 1., 0.);
    joints[31] = Mat4::from_translation(pivot)
        * Mat4::from_rotation_z(angle)
        * Mat4::from_translation(-pivot);
    Ok(CloudPose::try_new(joints, 32)?)
}
pub fn spawn(
    world: &mut World,
    handle: Handle<PointCloud<Robot>>,
    position: Vec3,
) -> super::common::Result<Entity> {
    Ok(world
        .spawn((
            PointCloud3d(handle),
            pose(0.)?,
            Transform::from_translation(position).with_scale(Vec3::splat(0.62)),
            SkinnedUniforms {
                point_size: 1.1,
                ..default()
            },
        ))
        .id())
}
