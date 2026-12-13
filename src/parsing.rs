use bevy::prelude::*;
use quick_xml::de::from_str;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::{Error, ErrorKind};

use crate::assets::*;
use crate::components::*;

// Model XML structures
#[derive(Debug, Deserialize)]
#[serde(rename = "model")]
pub struct ModelXml {
    pub voxels: VoxelsXml,
    #[serde(rename = "skeletonVoxelBindings")]
    pub bindings: SkeletonVoxelBindingsXml,
    pub skeleton: SkeletonXml,
}

#[derive(Debug, Deserialize)]
pub struct VoxelsXml {
    #[serde(rename = "voxel")]
    pub voxels: Vec<VoxelXml>,
}

#[derive(Debug, Deserialize)]
pub struct VoxelXml {
    #[serde(rename = "@x")]
    pub x: i32,
    #[serde(rename = "@y")]
    pub y: i32,
    #[serde(rename = "@z")]
    pub z: i32,
    #[serde(rename = "@r")]
    pub r: f32,
    #[serde(rename = "@g")]
    pub g: f32,
    #[serde(rename = "@b")]
    pub b: f32,
    #[serde(rename = "@a", default = "default_voxel_alpha")]
    pub a: f32,
}

fn default_voxel_alpha() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
pub struct SkeletonVoxelBindingsXml {
    #[serde(rename = "group")]
    pub groups: Vec<GroupXml>,
}

#[derive(Debug, Deserialize)]
pub struct GroupXml {
    #[serde(rename = "@constraintIndex")]
    pub constraint_index: u32,
    #[serde(rename = "voxel")]
    pub voxel_refs: Vec<VoxelRefXml>,
}

#[derive(Debug, Deserialize)]
pub struct VoxelRefXml {
    #[serde(rename = "@index")]
    pub index: usize,
}

#[derive(Debug, Deserialize)]
pub struct SkeletonXml {
    #[serde(rename = "particle")]
    pub particles: Vec<ParticleXml>,
    #[serde(rename = "stick")]
    pub sticks: Vec<StickXml>,
}

#[derive(Debug, Deserialize)]
pub struct ParticleXml {
    #[serde(rename = "@id")]
    pub id: u32,
    #[serde(rename = "@x")]
    pub x: f32,
    #[serde(rename = "@y")]
    pub y: f32,
    #[serde(rename = "@z")]
    pub z: f32,
}

#[derive(Debug, Deserialize)]
pub struct StickXml {
    #[serde(rename = "@a")]
    pub a: u32,
    #[serde(rename = "@b")]
    pub b: u32,
}

// Animation XML structures
#[derive(Debug, Deserialize)]
#[serde(rename = "animations")]
pub struct AnimationsXml {
    #[serde(rename = "animation")]
    pub animations: Vec<AnimationXml>,
}

#[derive(Debug, Deserialize)]
pub struct AnimationXml {
    #[serde(rename = "@comment")]
    pub comment: String,
    #[serde(rename = "@loop")]
    pub looped: u8,
    #[serde(rename = "@end")]
    pub end: f32,
    #[serde(rename = "@speed", default = "default_animation_speed")]
    pub speed: f32,
    #[serde(rename = "frame")]
    pub frames: Vec<FrameXml>,
}

fn default_animation_speed() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
pub struct FrameXml {
    #[serde(rename = "@time")]
    pub time: f32,
    #[serde(rename = "position")]
    pub positions: Vec<PositionXml>,
}

#[derive(Debug, Deserialize)]
pub struct PositionXml {
    #[serde(rename = "@x")]
    pub x: f32,
    #[serde(rename = "@y")]
    pub y: f32,
    #[serde(rename = "@z")]
    pub z: f32,
}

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

    // Prefer a nearby, non-collinear stick as the second axis. Directly connected
    // limb sticks can be almost straight, so include the next graph ring to avoid
    // a poorly conditioned twist axis at the elbow or knee.
    for bone in 0..stick_particle_indices.len() {
        let (a, b) = stick_particle_indices[bone];
        let rest_dir = bone_rest_dirs[bone];
        let mut best: Option<(usize, f32, Vec3)> = None;
        for (other, &(other_a, other_b)) in stick_particle_indices.iter().enumerate() {
            if bone == other {
                continue;
            }
            let directly_connected = shares_particle((a, b), (other_a, other_b));
            let distance = if directly_connected {
                1.0
            } else if stick_particle_indices.iter().enumerate().any(
                |(middle, &(middle_a, middle_b))| {
                    middle != bone
                        && middle != other
                        && shares_particle((a, b), (middle_a, middle_b))
                        && shares_particle((middle_a, middle_b), (other_a, other_b))
                },
            ) {
                2.0
            } else {
                continue;
            };
            let other_dir = (particle_positions[other_b] - particle_positions[other_a])
                .try_normalize()
                .unwrap_or(Vec3::ZERO);
            let projected = other_dir - rest_dir * other_dir.dot(rest_dir);
            // Divide by graph distance so a similarly useful direct neighbor wins.
            let strength = projected.length_squared() / distance;
            if strength > best.map_or(0.0, |(_, score, _)| score) {
                best = Some((other, strength, projected));
            }
        }
        if let Some((reference, _, axis)) = best.filter(|(_, score, _)| *score > 1e-6) {
            bone_reference_indices[bone] = Some(reference);
            bone_rest_axes[bone] = axis.normalize();
        } else {
            bone_rest_axes[bone] = stable_perpendicular(rest_dir);
        }
    }

    let voxels = &model_xml.voxels.voxels;
    let mut bone_by_voxel = vec![None; voxels.len()];
    let mut duplicate_bindings = 0usize;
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
            }
        }
    }

    // RWR occasionally repeats a voxel in multiple groups. The renderer supports
    // one bone per point, so keep the first constraint's assignment deterministically.
    let mut points = Vec::new();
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
        warn!("Model '{source}' contains {duplicate_bindings} duplicate voxel bindings; first constraint assignment was kept");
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

fn shares_particle(first: (usize, usize), second: (usize, usize)) -> bool {
    first.0 == second.0 || first.0 == second.1 || first.1 == second.0 || first.1 == second.1
}

fn stable_perpendicular(direction: Vec3) -> Vec3 {
    let reference =
        if direction.x.abs() <= direction.y.abs() && direction.x.abs() <= direction.z.abs() {
            Vec3::X
        } else if direction.y.abs() <= direction.z.abs() {
            Vec3::Y
        } else {
            Vec3::Z
        };
    (reference - direction * reference.dot(direction))
        .try_normalize()
        .unwrap_or(Vec3::X)
}

pub fn parse_animation_asset(xml_data: &str) -> Result<VoxelAnimationAsset, Error> {
    let anim_xml: AnimationsXml =
        from_str(xml_data).map_err(|error| Error::new(ErrorKind::InvalidData, error))?;

    let mut clips = Vec::new();
    let mut name_to_index = HashMap::new();

    for (idx, anim) in anim_xml.animations.into_iter().enumerate() {
        if !anim.speed.is_finite() || !anim.end.is_finite() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!(
                    "Animation '{}' has a non-finite speed or end time",
                    anim.comment
                ),
            ));
        }

        let mut keyframes: Vec<Keyframe> = anim
            .frames
            .into_iter()
            .map(|frame| Keyframe {
                time: frame.time,
                positions: frame
                    .positions
                    .into_iter()
                    .map(|pos| Vec3::new(pos.x, pos.y, pos.z))
                    .collect(),
            })
            .collect();
        if keyframes.iter().any(|frame| !frame.time.is_finite()) {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!(
                    "Animation '{}' contains a non-finite keyframe time",
                    anim.comment
                ),
            ));
        }
        keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));

        let clip = AnimationClip {
            looped: anim.looped == 1,
            end_time: anim.end,
            speed: anim.speed,
            keyframes,
        };

        name_to_index.insert(anim.comment, idx);
        name_to_index.insert(idx.to_string(), idx);
        clips.push(clip);
    }

    info!("Loaded {} animations", &clips.len());

    Ok(VoxelAnimationAsset {
        clips,
        name_to_index,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_voxel_model;

    const MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS: &str = r#"
        <model>
          <voxels>
            <voxel x="0" y="0" z="0" r="0.2" g="0.4" b="0.6" />
            <voxel x="1" y="0" z="0" r="1" g="1" b="1" a="1" />
          </voxels>
          <skeletonVoxelBindings>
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
        assert_eq!(model.points.len(), 1);
        assert_eq!(model.points[0].color.alpha, 1.0);
    }

    #[test]
    fn duplicate_binding_keeps_first_constraint_and_unbound_voxel_is_omitted() {
        let model = parse_voxel_model(MODEL_WITH_DUPLICATE_AND_UNBOUND_VOXELS).unwrap();
        assert_eq!(model.points.len(), 1);
        assert_eq!(model.points[0].bone_index, 0);
    }
}
