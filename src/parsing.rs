use quick_xml::de::from_str;
use serde::Deserialize;
use bevy::prelude::*;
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
    #[serde(rename = "@speed")]
    pub speed: f32,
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

// Parsing functions
pub fn parse_voxel_model(xml_data: &str) -> VoxelModelAsset {
    let model_xml: ModelXml = from_str(xml_data)
        .expect("Failed to deserialize model XML");
    // dbg!(&model_xml);

    let particle_ids_in_order: Vec<u32> = model_xml.skeleton.particles
        .iter()
        .map(|p| p.id)
        .collect();
    // dbg!(&particle_ids_in_order);

    let particles: HashMap<u32, Vec3> = model_xml.skeleton.particles
        .into_iter()
        .map(|p| (p.id, Vec3::new(p.x, p.y, p.z)))
        .collect();
    // dbg!(&particles);

    let sticks: Vec<Stick> = model_xml.skeleton.sticks
        .into_iter()
        .map(|s| Stick { a: s.a, b: s.b })
        .collect();
    // dbg!(&sticks);

    let mut rest_positions = [Vec3::ZERO; 17];
    let mut inverse_bind = [Mat4::IDENTITY; 17];
    for (i, stick) in sticks.iter().enumerate() {
        if i >= 17 { break; }
        let parent_pos = particles.get(&stick.a).copied().unwrap_or(Vec3::ZERO);
        rest_positions[i] = parent_pos;
        inverse_bind[i] = Mat4::from_translation(-parent_pos);
    }
    // dbg!(&rest_positions);
    // dbg!(&inverse_bind);

    let voxels_by_index: HashMap<usize, VoxelXml> = model_xml.voxels.voxels
        .into_iter()
        .enumerate()
        .map(|(idx, v)| (idx, v))
        .collect();
    // dbg!(&voxels_by_index);

    let mut point_cloud = Vec::new();
    for group in model_xml.bindings.groups {
        let bone_idx = group.constraint_index as usize;
        if bone_idx >= 17 { continue; }
        let rest = rest_positions[bone_idx];
        for voxel_ref in group.voxel_refs {
            if let Some(vox) = voxels_by_index.get(&voxel_ref.index) {
                let world_pos = Vec3::new(vox.x as f32, vox.y as f32, vox.z as f32);
                // let local_pos = world_pos - rest;
                // todo!("fix this back to -rest");
                let local_pos = world_pos;
                let color = Vec4::new(vox.r, vox.g, vox.b, vox.a);
                let vertex = GpuPointVertex {
                    position: [local_pos.x, local_pos.y, local_pos.z, 0.0],
                    normal: [0.0, 1.0, 0.0, 0.0],
                    color: color.to_array(),
                    bone_index: bone_idx as u32,
                    _pad: 0,
                };
                point_cloud.push(vertex);
            }
        }
    }
    // dbg!(&point_cloud);

    VoxelModelAsset {
        point_cloud,
        inverse_bind_poses: inverse_bind,
        bone_rest_positions: rest_positions,
        sticks,
        particle_rest_positions: particles,
        particle_ids_in_order
    }
}

pub fn parse_animation_asset(xml_data: &str) -> VoxelAnimationAsset {
    let anim_xml: AnimationsXml = from_str(xml_data)
        .expect("Failed to deserialize animation XML");

    let mut clips = Vec::new();
    let mut name_to_index = HashMap::new();

    for (idx, anim) in anim_xml.animations.into_iter().enumerate() {
        let keyframes = anim.frames.into_iter()
            .map(|frame| {
                let positions: Vec<Vec3> = frame.positions
                    .into_iter()
                    .map(|pos| Vec3::new(pos.x, pos.y, pos.z))
                    .collect();
                Keyframe {
                    time: frame.time,
                    positions,
        }
    })
    .collect();

        let clip = AnimationClip {
            name: anim.comment.clone(),
            looped: anim.looped == 1,
            end_time: anim.end,
            speed: anim.speed,
            keyframes,
        };

        name_to_index.insert(anim.comment.clone(), idx);
        name_to_index.insert(idx.to_string(), idx);
        clips.push(clip);
    }

    VoxelAnimationAsset { clips, name_to_index }
}