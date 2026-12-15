//! Shared world-space skeleton geometry for viewer gizmos and photographs.
use bevy::prelude::*;
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::components::SkeletonData;

#[derive(Default)]
pub(super) struct WorldPose {
    pub joints: Vec<Vec3>,
}

impl WorldPose {
    /// Transform each particle once and reuse the allocation across characters.
    pub fn update(
        &mut self,
        model: &VoxelModelAsset,
        skeleton: &SkeletonData,
        transform: &GlobalTransform,
        bind_pose: bool,
    ) {
        let positions = if bind_pose {
            &model.rest_particle_positions
        } else {
            &skeleton.particle_positions
        };
        self.joints.clear();
        self.joints
            .extend(positions.iter().map(|&p| transform.transform_point(p)));
    }

    /// Keep the original bone index even if a viewer skips an invalid stick.
    pub fn sticks<'a>(
        &'a self,
        model: &'a VoxelModelAsset,
    ) -> impl Iterator<Item = Option<(usize, Vec3, Vec3)>> + 'a {
        model
            .stick_particle_indices
            .iter()
            .enumerate()
            .map(|(bone, &(a, b))| Some((bone, *self.joints.get(a)?, *self.joints.get(b)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipping_a_missing_endpoint_preserves_indices_and_shared_joints() {
        let mut model = bevy_rwr_assets::parse_voxel_model(include_str!(
            "../assets/soldier_agent_female_xmas.model"
        ))
        .unwrap();
        model.stick_particle_indices = vec![(0, 1), (1, 3), (1, 2)];
        let pose = WorldPose {
            joints: vec![Vec3::X, Vec3::Y, Vec3::Z],
        };
        assert_eq!(
            pose.sticks(&model).collect::<Vec<_>>(),
            [
                Some((0, Vec3::X, Vec3::Y)),
                None,
                Some((2, Vec3::Y, Vec3::Z))
            ]
        );
    }
}
