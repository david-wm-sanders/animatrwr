//! Resolve particle IDs to dense indices before assigning voxels to sticks.
use crate::{MAX_BONES, VoxelModelAsset, VoxelPoint, VoxelPosition, VoxelPositionError};
use bevy::prelude::*;
use rwr_data::xml::ModelXml;

/// Failure to parse a model or convert a retained voxel to the renderer's grid.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VoxelModelError {
    /// Malformed XML or invalid skeleton and binding data.
    #[error("{0}")]
    Data(#[from] rwr_data::Error),
    /// A bound voxel lies outside the supported rest grid.
    #[error("voxel {index} has {source}")]
    InvalidPosition {
        /// Zero-based XML index, before filtering unbound voxels.
        index: usize,
        /// The first invalid coordinate and its original value.
        #[source]
        source: VoxelPositionError,
    },
}

/// Parses a voxel model, keeping the first constraint for each bound voxel.
///
/// Unbound points and sticks beyond [`MAX_BONES`] are omitted from rendering.
///
/// # Errors
///
/// Returns the underlying document error or the index and coordinate of an invalid retained voxel.
pub fn parse_voxel_model(xml_data: &str) -> Result<VoxelModelAsset, VoxelModelError> {
    parse_voxel_model_with_source(xml_data, "<input>")
}

pub(crate) fn parse_voxel_model_with_source(
    xml_data: &str,
    source: &str,
) -> Result<VoxelModelAsset, VoxelModelError> {
    let model = ModelXml::from_xml(xml_data)?.validate_constraints(MAX_BONES)?;
    VoxelModelAsset::from_model(model, source)
}

impl VoxelModelAsset {
    /// Consume resolved data. A voxel is rendered only if its first binding
    /// refers to a stick in the retained prefix.
    /// The source label identifies this model in warnings. Callers supply the path when reporting errors.
    ///
    /// Returns [`VoxelModelError::InvalidPosition`] if a retained voxel lies outside the rest grid.
    pub fn from_model(model: rwr_data::Model, source: &str) -> Result<Self, VoxelModelError> {
        let particle_count = model.particles.len();
        let particle_positions: Vec<Vec3> = model
            .particles
            .into_iter()
            .map(|p| Vec3::new(p.x, p.y, p.z))
            .collect();
        let mut stick_particle_indices = model.sticks;
        if stick_particle_indices.len() > MAX_BONES {
            warn!(
                "Model '{source}' has {} sticks; only the first {} can be skinned",
                stick_particle_indices.len(),
                MAX_BONES
            );
            stick_particle_indices.truncate(MAX_BONES);
        }
        let mut bone_rest_dirs = [Vec3::Y; MAX_BONES];
        let mut bone_rest_axes = [Vec3::X; MAX_BONES];
        let mut bone_reference_indices = [None; MAX_BONES];
        let mut inverse_bind_poses = [Mat4::IDENTITY; MAX_BONES];

        for (i, &(idx_a, idx_b)) in stick_particle_indices.iter().enumerate() {
            let pos_a = particle_positions[idx_a];
            let pos_b = particle_positions[idx_b];

            bone_rest_dirs[i] = (pos_b - pos_a).try_normalize().unwrap_or(Vec3::Y);
            inverse_bind_poses[i] = Mat4::from_translation(-pos_a);
        }

        for bone in 0..stick_particle_indices.len() {
            (bone_reference_indices[bone], bone_rest_axes[bone]) = crate::skeleton::rest_frame(
                bone,
                &stick_particle_indices,
                &particle_positions,
                bone_rest_dirs[bone],
            );
        }

        let rwr_data::Diagnostics {
            unbound_voxels,
            duplicate_bindings,
            ignored_groups,
        } = model.diagnostics;
        for group in ignored_groups {
            let bone_idx = model.groups[group].constraint_index;
            warn!(
                "Skipping voxel binding for bone index {bone_idx}; maximum supported index is {}",
                MAX_BONES - 1
            );
        }
        let points = bound_points(
            model.voxels,
            model.first_bindings,
            stick_particle_indices.len(),
        )?;
        if unbound_voxels > 0 {
            warn!(
                "Model '{source}' contains {unbound_voxels} unbound voxels; they will not be rendered"
            );
        }
        if duplicate_bindings > 0 {
            warn!(
                "Model '{source}' contains {duplicate_bindings} duplicate voxel bindings; first constraint assignment was kept"
            );
        }

        let mut bounds_min = Vec3::splat(f32::INFINITY);
        let mut bounds_max = Vec3::splat(f32::NEG_INFINITY);
        for position in particle_positions
            .iter()
            .copied()
            .chain(points.iter().map(|p| p.position.as_vec3()))
        {
            bounds_min = bounds_min.min(position);
            bounds_max = bounds_max.max(position);
        }
        let rest_pose_center = if bounds_min.is_finite() && bounds_max.is_finite() {
            (bounds_min + bounds_max) * 0.5
        } else {
            Vec3::ZERO
        };

        Ok(Self {
            point_count: points.len(),
            points,
            rest_pose_center,
            rest_particle_positions: particle_positions,
            inverse_bind_poses,
            bone_rest_dirs,
            bone_rest_axes,
            bone_reference_indices,
            stick_particle_indices,
            particle_count,
        })
    }
}

fn bound_points(
    voxels: Vec<rwr_data::xml::VoxelXml>,
    first_bindings: Vec<Option<u32>>,
    stick_count: usize,
) -> Result<Vec<VoxelPoint>, VoxelModelError> {
    let supported = |bone: u32| (bone as usize) < stick_count;
    let point_count = first_bindings
        .iter()
        .filter(|bone| bone.is_some_and(supported))
        .count();
    let mut points = Vec::with_capacity(point_count);
    for (index, (vox, binding)) in voxels.into_iter().zip(first_bindings).enumerate() {
        let Some(bone_index) = binding.filter(|&bone| supported(bone)) else {
            continue;
        };
        points.push(VoxelPoint {
            position: VoxelPosition::new(vox.x, vox.y, vox.z)
                .map_err(|source| VoxelModelError::InvalidPosition { index, source })?,
            color: LinearRgba::from(Color::srgba(vox.r, vox.g, vox.b, vox.a)),
            bone_index,
        });
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{Color, LinearRgba, Vec3};
    use std::error::Error as _;

    use super::parse_voxel_model;
    use crate::{MAX_BONES, VoxelModelError, VoxelPositionError};

    const MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS: &str = r#"
        <model>
          <voxels>
            <voxel x="0" y="0" z="0" r="0.2" g="0.4" b="0.6" />
            <voxel x="1" y="0" z="0" r="1" g="1" b="1" a="1" />
            <voxel x="2" y="1" z="0" r="0.6" g="0.4" b="0.2" a="0.5" />
          </voxels>
          <skeletonVoxelBindings>
            <group constraintIndex="1"><voxel index="2" /></group>
            <group constraintIndex="0"><voxel index="0" /></group>
            <group constraintIndex="1"><voxel index="0" /></group>
          </skeletonVoxelBindings>
          <skeleton>
            <particle id="0" x="0" y="0" z="0" />
            <particle id="1" x="0" y="1" z="0" />
            <particle id="2" x="1" y="1" z="0" />
            <stick a="0" b="1" />
            <stick a="1" b="2" />
          </skeleton>
        </model>
    "#;

    #[test]
    #[expect(clippy::float_cmp, reason = "The opaque default is exactly one")]
    fn missing_voxel_alpha_defaults_to_opaque() {
        let model = parse_voxel_model(MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS).unwrap();
        assert_eq!(model.points[0].color.alpha, 1.0);
    }

    #[test]
    fn preallocates_bound_points_in_source_order_using_the_first_binding() {
        let model = parse_voxel_model(MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS).unwrap();
        assert_eq!(model.points.len(), 2);
        assert_eq!(model.point_count, model.points.len());
        assert_eq!(model.points.capacity(), model.points.len());
        let first = &model.points[0];
        assert_eq!(first.position.as_vec3(), Vec3::ZERO);
        assert_eq!(
            first.color,
            LinearRgba::from(Color::srgba(0.2, 0.4, 0.6, 1.0))
        );
        assert_eq!(first.bone_index, 0);
        let second = &model.points[1];
        assert_eq!(second.position.as_vec3(), Vec3::new(2.0, 1.0, 0.0));
        assert_eq!(
            second.color,
            LinearRgba::from(Color::srgba(0.6, 0.4, 0.2, 0.5))
        );
        assert_eq!(second.bone_index, 1);
    }

    #[test]
    fn validates_only_retained_coordinates_with_the_original_xml_index() {
        let xml = MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS
            .replace(r#"x="1" y="0" z="0" r="#, r#"x="10000" y="0" z="0" r="#);
        assert_eq!(parse_voxel_model(&xml).unwrap().point_count, 2);
        let invalid = xml.replace(r#"x="2" y="1""#, r#"x="2" y="-257""#);
        let error = parse_voxel_model(&invalid).unwrap_err();
        assert!(matches!(
            error,
            VoxelModelError::InvalidPosition { index: 2, .. }
        ));
        assert_eq!(
            error.source().unwrap().downcast_ref::<VoxelPositionError>(),
            Some(&VoxelPositionError {
                axis: 'y',
                value: -257
            })
        );
        assert_eq!(
            error.to_string(),
            "voxel 2 has y=-257 outside the allowed range -256..=255"
        );
        let fractional = xml.replace(r#"x="2""#, r#"x="2.5""#);
        assert!(matches!(
            parse_voxel_model(&fractional),
            Err(VoxelModelError::Data(rwr_data::Error::Xml(_)))
        ));
    }

    #[test]
    fn unsupported_first_bindings_leave_no_points_or_spare_capacity() {
        let xml = MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS
            .replace(
                r#"constraintIndex="1"><voxel index="2""#,
                &format!(r#"constraintIndex="{MAX_BONES}"><voxel index="2""#),
            )
            .replace(
                r#"constraintIndex="0"><voxel index="0""#,
                &format!(r#"constraintIndex="{MAX_BONES}"><voxel index="0""#),
            );
        let model = parse_voxel_model(&xml).unwrap();
        assert!(model.points.is_empty());
        assert_eq!(model.point_count, 0);
        assert_eq!(model.points.capacity(), 0);
    }

    #[test]
    fn rejects_bad_xml_and_dangling_particle_and_voxel_references() {
        let xml = MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS;
        for bad in [
            "<model>".to_owned(),
            xml.replace("id=\"2\"", "id=\"1\""),
            xml.replace("b=\"2\"", "b=\"9\""),
            xml.replace("index=\"0\"", "index=\"42\""),
            xml.replace("constraintIndex=\"1\"", "constraintIndex=\"5\""),
        ] {
            let error = parse_voxel_model(&bad).unwrap_err();
            assert!(matches!(error, VoxelModelError::Data(_)));
            assert!(error.source().unwrap().is::<rwr_data::Error>());
        }
    }

    #[test]
    fn maps_sparse_particle_ids_to_frame_order() {
        let xml = MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS
            .replace("id=\"2\"", "id=\"42\"")
            .replace("b=\"2\"", "b=\"42\"");
        let model = parse_voxel_model(&xml).unwrap();
        assert_eq!(model.stick_particle_indices, [(0, 1), (1, 2)]);
    }
}
