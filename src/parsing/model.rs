//! Resolve particle IDs to dense indices before assigning voxels to sticks.
use bevy::prelude::*;
use quick_xml::de::from_str;
use std::collections::HashMap;
use std::io::{Error, ErrorKind};

use super::ModelXml;
use crate::assets::VoxelModelAsset;
use crate::components::{MAX_BONES, VoxelPoint};

/// Parses a voxel model, keeping the first constraint for each bound voxel.
///
/// Unbound points and sticks beyond [`MAX_BONES`] are omitted from rendering.
///
/// # Errors
///
/// Returns invalid data for malformed XML, duplicate particle IDs, unknown
/// particle or voxel references, or a binding to a missing supported stick.
pub fn parse_voxel_model(xml_data: &str) -> Result<VoxelModelAsset, Error> {
    parse_voxel_model_with_source(xml_data, "<input>")
}

pub(crate) fn parse_voxel_model_with_source(
    xml_data: &str,
    source: &str,
) -> Result<VoxelModelAsset, Error> {
    let model_xml: ModelXml =
        from_str(xml_data).map_err(|error| Error::new(ErrorKind::InvalidData, error))?;

    let particle_count = model_xml.skeleton.particles.len();
    let mut particle_index_by_id = HashMap::with_capacity(particle_count);
    for (idx, particle) in model_xml.skeleton.particles.iter().enumerate() {
        if particle_index_by_id.insert(particle.id, idx).is_some() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("Duplicate skeleton particle id {}", particle.id),
            ));
        }
    }

    let particle_positions: Vec<Vec3> = model_xml
        .skeleton
        .particles
        .iter()
        .map(|p| Vec3::new(p.x, p.y, p.z))
        .collect();

    if model_xml.skeleton.sticks.len() > MAX_BONES {
        warn!(
            "Model '{source}' has {} sticks; only the first {} can be skinned",
            model_xml.skeleton.sticks.len(),
            MAX_BONES
        );
    }

    let mut stick_particle_indices =
        Vec::with_capacity(model_xml.skeleton.sticks.len().min(MAX_BONES));
    let mut bone_rest_dirs = [Vec3::Y; MAX_BONES];
    let mut bone_rest_axes = [Vec3::X; MAX_BONES];
    let mut bone_reference_indices = [None; MAX_BONES];
    let mut inverse_bind_poses = [Mat4::IDENTITY; MAX_BONES];

    for (i, stick) in model_xml.skeleton.sticks.iter().enumerate() {
        let idx_a = *particle_index_by_id.get(&stick.a).ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidData,
                format!("Stick {i} references unknown particle {}", stick.a),
            )
        })?;
        let idx_b = *particle_index_by_id.get(&stick.b).ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidData,
                format!("Stick {i} references unknown particle {}", stick.b),
            )
        })?;

        if i >= MAX_BONES {
            continue;
        }

        let pos_a = particle_positions[idx_a];
        let pos_b = particle_positions[idx_b];

        stick_particle_indices.push((idx_a, idx_b));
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

    let voxels = &model_xml.voxels.voxels;
    let mut bone_by_voxel = vec![None; voxels.len()];
    let mut duplicate_bindings = 0usize;
    let mut point_count = 0;
    for group in model_xml.bindings.groups {
        let bone_idx = group.constraint_index as usize;
        if bone_idx < MAX_BONES && bone_idx >= stick_particle_indices.len() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("Voxel binding references missing bone/stick {bone_idx}"),
            ));
        }
        if bone_idx >= MAX_BONES {
            warn!(
                "Skipping voxel binding for bone index {bone_idx}; maximum supported index is {}",
                MAX_BONES - 1
            );
        }
        for voxel_ref in group.voxel_refs {
            if voxels.get(voxel_ref.index).is_none() {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    format!(
                        "Bone {bone_idx} references missing voxel {}",
                        voxel_ref.index
                    ),
                ));
            }
            if bone_by_voxel[voxel_ref.index].is_some() {
                duplicate_bindings += 1;
            } else {
                bone_by_voxel[voxel_ref.index] = Some(bone_idx);
                if bone_idx < MAX_BONES {
                    point_count += 1;
                }
            }
        }
    }

    // RWR occasionally repeats a voxel in multiple groups. The renderer supports
    // one bone per point, so keep the first constraint's assignment deterministically.
    let mut points = Vec::with_capacity(point_count);
    for (voxel_index, bone_idx) in bone_by_voxel.iter().copied().enumerate() {
        let Some(bone_idx) = bone_idx else { continue };
        if bone_idx >= MAX_BONES {
            continue;
        }
        let vox = &voxels[voxel_index];
        points.push(VoxelPoint {
            position: Vec3::new(vox.x as f32, vox.y as f32, vox.z as f32),
            color: LinearRgba::from(Color::srgba(vox.r, vox.g, vox.b, vox.a)),
            bone_index: bone_idx as u32,
        });
    }

    let unbound_voxels = bone_by_voxel.iter().filter(|bone| bone.is_none()).count();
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
        .chain(points.iter().map(|p| p.position))
    {
        bounds_min = bounds_min.min(position);
        bounds_max = bounds_max.max(position);
    }
    let rest_pose_center = if bounds_min.is_finite() && bounds_max.is_finite() {
        (bounds_min + bounds_max) * 0.5
    } else {
        Vec3::ZERO
    };

    Ok(VoxelModelAsset {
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

#[cfg(test)]
mod tests {
    use bevy::prelude::{Color, LinearRgba, Vec3};

    use super::parse_voxel_model;
    use crate::components::MAX_BONES;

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
        assert_eq!(first.position, Vec3::ZERO);
        assert_eq!(
            first.color,
            LinearRgba::from(Color::srgba(0.2, 0.4, 0.6, 1.0))
        );
        assert_eq!(first.bone_index, 0);
        let second = &model.points[1];
        assert_eq!(second.position, Vec3::new(2.0, 1.0, 0.0));
        assert_eq!(
            second.color,
            LinearRgba::from(Color::srgba(0.6, 0.4, 0.2, 0.5))
        );
        assert_eq!(second.bone_index, 1);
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
            assert_eq!(
                parse_voxel_model(&bad).unwrap_err().kind(),
                std::io::ErrorKind::InvalidData
            );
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
