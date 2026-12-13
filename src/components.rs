use bevy::prelude::*;

use crate::assets::{VoxelAnimationAsset, VoxelModelAsset};

pub const MAX_BONES: usize = 17;

#[derive(Copy, Clone, Debug)]
pub struct VoxelPoint {
    pub position: Vec3,
    pub color: LinearRgba,
    pub bone_index: u32,
}

#[derive(Component, Clone, Debug)]
pub struct SkeletonData {
    pub bone_matrices: [Mat4; MAX_BONES],
    pub skin_matrices: [Mat4; MAX_BONES],
}

impl Default for SkeletonData {
    fn default() -> Self {
        Self {
            bone_matrices: [Mat4::IDENTITY; MAX_BONES],
            skin_matrices: [Mat4::IDENTITY; MAX_BONES],
        }
    }
}

/// Asset handles are stored on each character, allowing characters to use different models.
#[derive(Component, Clone)]
pub struct VoxelModelRef(pub Handle<VoxelModelAsset>);

/// Animation asset selection belongs to each character rather than a global resource.
#[derive(Component, Clone)]
pub struct AnimationSet(pub Handle<VoxelAnimationAsset>);

#[derive(Component, Clone)]
pub struct AnimationPlayer {
    pub clip_name: String,
    pub time: f32,
    pub playing: bool,
    pub speed: f32,
}

impl AnimationPlayer {
    /// Switch clips while retaining the old pose for an optional cross-fade.
    pub fn play_clip(
        &mut self,
        transition: &mut ClipTransition,
        clip_name: impl Into<String>,
        blend_seconds: f32,
    ) {
        let clip_name = clip_name.into();
        if self.clip_name == clip_name {
            return;
        }

        transition.outgoing = (blend_seconds > 0.0).then(|| OutgoingClip {
            clip_name: self.clip_name.clone(),
            time: self.time,
            playing: self.playing,
            speed: self.speed,
            elapsed: 0.0,
            duration: blend_seconds,
        });
        self.clip_name = clip_name;
        self.time = 0.0;
        self.playing = true;
    }
}

#[derive(Component, Default, Clone)]
pub struct ClipTransition {
    pub outgoing: Option<OutgoingClip>,
}

#[derive(Clone)]
pub struct OutgoingClip {
    pub clip_name: String,
    pub time: f32,
    pub playing: bool,
    pub speed: f32,
    pub elapsed: f32,
    pub duration: f32,
}

/// Added with `spawn_voxel_character`; the plugin resolves assets and builds render entities.
#[derive(Component)]
pub struct PendingVoxelCharacter {
    pub model: Handle<VoxelModelAsset>,
    pub animations: Handle<VoxelAnimationAsset>,
    pub clip_name: String,
    pub transform: Transform,
    pub time: f32,
    pub speed: f32,
    pub playing: bool,
}

#[derive(Component)]
pub struct SkinnedMeshInstance {
    pub skeleton: Entity,
    pub model: Handle<VoxelModelAsset>,
}

#[derive(Resource)]
pub struct AnimationViewer {
    pub show_sticks: bool,
    pub show_ui: bool,
    pub bypass_skinning: bool,
    /// 0 = model colors, 1 = per-constraint palette.
    pub bone_colors: bool,
    pub search_open: bool,
    pub search_query: String,
}

impl Default for AnimationViewer {
    fn default() -> Self {
        Self {
            show_sticks: false,
            show_ui: true,
            bypass_skinning: false,
            bone_colors: false,
            search_open: false,
            search_query: String::new(),
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct AnimationFinished {
    pub entity: Entity,
    pub clip_name: String,
}
