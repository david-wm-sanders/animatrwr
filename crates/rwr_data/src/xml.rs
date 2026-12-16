//! XML wire types. Particle IDs are resolved during model parsing.
//! Animation positions use the order of particles in the model.
use serde::Deserialize;
// Model XML structures
/// Raw `<model>` document before reference validation.
#[derive(Debug, Deserialize)]
#[serde(rename = "model")]
pub struct ModelXml {
    /// Voxel table in source order.
    pub voxels: VoxelsXml,
    /// Assignments of voxel indices to constraints.
    #[serde(rename = "skeletonVoxelBindings")]
    pub bindings: SkeletonVoxelBindingsXml,
    /// Rest particles and constraints.
    pub skeleton: SkeletonXml,
}

/// Source geometry table.
#[derive(Debug, Deserialize)]
pub struct VoxelsXml {
    /// Voxels addressed by zero-based binding indices.
    #[serde(rename = "voxel")]
    pub voxels: Vec<VoxelXml>,
}

/// One colored voxel before conversion to linear RGBA.
#[derive(Debug, Deserialize, PartialEq)]
pub struct VoxelXml {
    /// X coordinate in model space.
    #[serde(rename = "@x")]
    pub x: i32,
    /// Y coordinate in model space.
    #[serde(rename = "@y")]
    pub y: i32,
    /// Z coordinate in model space.
    #[serde(rename = "@z")]
    pub z: i32,
    /// Red channel in sRGB.
    #[serde(rename = "@r")]
    pub r: f32,
    /// Green channel in sRGB.
    #[serde(rename = "@g")]
    pub g: f32,
    /// Blue channel in sRGB.
    #[serde(rename = "@b")]
    pub b: f32,
    /// Opacity. Missing values default to one.
    #[serde(rename = "@a", default = "default_voxel_alpha")]
    pub a: f32,
}

fn default_voxel_alpha() -> f32 {
    1.0
}

/// Bindings from `<skeletonVoxelBindings>`.
#[derive(Debug, Deserialize)]
pub struct SkeletonVoxelBindingsXml {
    /// Groups in source order, which determines duplicate precedence.
    #[serde(rename = "group")]
    pub groups: Vec<GroupXml>,
}

/// Voxels assigned to a single constraint.
#[derive(Debug, Deserialize)]
pub struct GroupXml {
    /// Zero-based stick index.
    #[serde(rename = "@constraintIndex")]
    pub constraint_index: u32,
    /// References into the source voxel table. A group can be empty after editing.
    #[serde(rename = "voxel", default)]
    pub voxel_refs: Vec<VoxelRefXml>,
}

/// A single voxel binding.
#[derive(Debug, Deserialize)]
pub struct VoxelRefXml {
    /// Zero-based voxel index.
    #[serde(rename = "@index")]
    pub index: usize,
}

/// Raw skeleton before particle ID resolution.
#[derive(Debug, Deserialize)]
pub struct SkeletonXml {
    /// Rest particles in animation frame order.
    #[serde(rename = "particle")]
    pub particles: Vec<ParticleXml>,
    /// Connections in constraint order.
    #[serde(rename = "stick")]
    pub sticks: Vec<StickXml>,
}

/// A rest-pose joint identified by a source ID.
#[derive(Debug, Deserialize, PartialEq)]
pub struct ParticleXml {
    /// ID referenced by stick endpoints.
    #[serde(rename = "@id")]
    pub id: u32,
    /// X coordinate in model space.
    #[serde(rename = "@x")]
    pub x: f32,
    /// Y coordinate in model space.
    #[serde(rename = "@y")]
    pub y: f32,
    /// Z coordinate in model space.
    #[serde(rename = "@z")]
    pub z: f32,
    /// Authored inverse mass, when supplied.
    #[serde(rename = "@invMass")]
    pub inv_mass: Option<f32>,
    /// Joint name, including an explicitly empty string.
    #[serde(rename = "@name")]
    pub name: Option<String>,
    /// Source body area identifier. Unrecognised integer hints are retained.
    #[serde(rename = "@bodyAreaHint")]
    pub body_area_hint: Option<i32>,
}

/// Directed connection between two source particles.
#[derive(Debug, Deserialize)]
pub struct StickXml {
    /// Origin particle ID.
    #[serde(rename = "@a")]
    pub a: u32,
    /// End particle ID.
    #[serde(rename = "@b")]
    pub b: u32,
}

// Animation XML structures
/// Raw `<animations>` document.
#[derive(Debug, Deserialize)]
#[serde(rename = "animations")]
pub struct AnimationsXml {
    /// Actions in source order.
    #[serde(rename = "animation")]
    pub animations: Vec<AnimationXml>,
}

/// Source metadata and poses for one action.
#[derive(Debug, Deserialize)]
pub struct AnimationXml {
    /// Human-readable clip name.
    #[serde(rename = "@comment")]
    pub comment: String,
    /// A value of one marks a looping clip.
    #[serde(rename = "@loop")]
    pub looped: u8,
    /// Duration in seconds.
    #[serde(rename = "@end")]
    pub end: f32,
    /// Playback multiplier, defaulting to one.
    #[serde(rename = "@speed", default = "default_animation_speed")]
    pub speed: f32,
    /// Frames before time sorting.
    #[serde(rename = "frame")]
    pub frames: Vec<FrameXml>,
}

fn default_animation_speed() -> f32 {
    1.0
}

/// A pose sampled at a source timestamp.
#[derive(Debug, Deserialize)]
pub struct FrameXml {
    /// Timestamp in seconds.
    #[serde(rename = "@time")]
    pub time: f32,
    /// Positions in skeleton particle order.
    #[serde(rename = "position")]
    pub positions: Vec<PositionXml>,
}

/// One animated joint position.
#[derive(Debug, Deserialize)]
pub struct PositionXml {
    /// X coordinate in model space.
    #[serde(rename = "@x")]
    pub x: f32,
    /// Y coordinate in model space.
    #[serde(rename = "@y")]
    pub y: f32,
    /// Z coordinate in model space.
    #[serde(rename = "@z")]
    pub z: f32,
}
