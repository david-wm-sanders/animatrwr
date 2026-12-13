//! XML wire types. Particle IDs are resolved during model parsing.
//! Animation positions use the order of particles in the model.
use serde::Deserialize;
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
