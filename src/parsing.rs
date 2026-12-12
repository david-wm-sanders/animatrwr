use bevy::prelude::*;
use quick_xml::de::from_str;
use serde::Deserialize;
use std::collections::HashMap;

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
    #[serde(rename = "@a")]
    pub a: f32,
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
    #[serde(rename = "frame")]
    pub frames: Vec<FrameXml>,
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

pub fn parse_voxel_model(xml_data: &str) -> VoxelModelAsset {
    let model_xml: ModelXml = from_str(xml_data).expect("Failed to deserialize model XML");

    let particle_count = model_xml.skeleton.particles.len();
    let particle_index_by_id: HashMap<u32, usize> = model_xml
        .skeleton
        .particles
        .iter()
        .enumerate()
        .map(|(idx, p)| (p.id, idx))
        .collect();

    let particle_positions: Vec<Vec3> = model_xml
        .skeleton
        .particles
        .iter()
        .map(|p| Vec3::new(p.x, p.y, p.z))
        .collect();

    let mut stick_particle_indices = Vec::with_capacity(model_xml.skeleton.sticks.len().min(17));
    let mut bone_rest_dirs = [Vec3::Y; 17];
    let mut inverse_bind_poses = [Mat4::IDENTITY; 17];

    for (i, stick) in model_xml.skeleton.sticks.iter().take(17).enumerate() {
        let idx_a = *particle_index_by_id
            .get(&stick.a)
            .expect("Stick references unknown particle a");
        let idx_b = *particle_index_by_id
            .get(&stick.b)
            .expect("Stick references unknown particle b");

        let pos_a = particle_positions[idx_a];
        let pos_b = particle_positions[idx_b];

        stick_particle_indices.push((idx_a, idx_b));
        bone_rest_dirs[i] = (pos_b - pos_a).try_normalize().unwrap_or(Vec3::Y);
        inverse_bind_poses[i] = Mat4::from_translation(-pos_a);
    }

    let voxels = &model_xml.voxels.voxels;
    let mut points = Vec::new();
    for group in model_xml.bindings.groups {
        let bone_idx = group.constraint_index as usize;
        if bone_idx >= 17 {
            continue;
        }
        for voxel_ref in group.voxel_refs {
            if let Some(vox) = voxels.get(voxel_ref.index) {
                points.push(VoxelPoint {
                    position: Vec3::new(vox.x as f32, vox.y as f32, vox.z as f32),
                    color: LinearRgba::from(Color::srgba(vox.r, vox.g, vox.b, vox.a)),
                    bone_index: bone_idx as u32,
                });
            }
        }
    }

    VoxelModelAsset {
        points,
        inverse_bind_poses,
        bone_rest_dirs,
        stick_particle_indices,
        particle_count,
    }
}

pub fn parse_animation_asset(xml_data: &str) -> VoxelAnimationAsset {
    let anim_xml: AnimationsXml = from_str(xml_data).expect("Failed to deserialize animation XML");

    let mut clips = Vec::new();
    let mut name_to_index = HashMap::new();

    for (idx, anim) in anim_xml.animations.into_iter().enumerate() {
        let keyframes = anim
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

        let clip = AnimationClip {
            looped: anim.looped == 1,
            end_time: anim.end,
            keyframes,
        };

        name_to_index.insert(anim.comment, idx);
        name_to_index.insert(idx.to_string(), idx);
        clips.push(clip);
    }

    info!("Loaded {} animations", &clips.len());

    VoxelAnimationAsset {
        clips,
        name_to_index,
    }
}
