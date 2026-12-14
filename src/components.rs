//! Character components, pose data and playback messages.
//! Each character owns its player and asset handles. Its two mesh children
//! refer back to the same [`SkeletonData`] through [`SkinnedMeshInstance`].
use bevy::prelude::*;

use crate::assets::{AnimationClip, VoxelAnimationAsset, VoxelModelAsset};

/// Maximum supported sticks per character, mirrored in `skinned_billboard.wesl`.
pub const MAX_BONES: usize = 17;

/// A voxel in model rest space, rigidly attached to one stick.
#[derive(Copy, Clone, Debug)]
pub struct VoxelPoint {
    /// Billboard center in model coordinates.
    pub position: Vec3,
    /// Linear RGBA before packing for the GPU.
    pub color: LinearRgba,
    /// Zero-based index into the supported sticks.
    pub bone_index: u32,
}

/// The most recently evaluated pose in model space.
#[derive(Component, Clone, Debug)]
pub struct SkeletonData {
    /// Interpolated joint positions shared by bone evaluation and stick overlays.
    pub particle_positions: Vec<Vec3>,
    /// Animated bone orientations and origins before inverse binding.
    pub bone_matrices: [Mat4; MAX_BONES],
    /// Bone matrices multiplied by inverse bind poses, ready for the shader.
    pub skin_matrices: [Mat4; MAX_BONES],
}

impl Default for SkeletonData {
    fn default() -> Self {
        Self {
            particle_positions: Vec::new(),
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

/// Playback state for the character’s current [`AnimationSet`].
#[derive(Component, Clone)]
pub struct AnimationPlayer {
    /// Clip comment or decimal clip index.
    pub clip_name: String,
    /// Position in the clip in seconds.
    pub time: f32,
    /// Whether to advance the clock during updates.
    pub playing: bool,
    /// Playback multiplier applied to the clip speed. Negative values play in reverse.
    pub speed: f32,
}

impl AnimationPlayer {
    pub(crate) fn finished_clip_restart_time(&self, clip: &AnimationClip) -> Option<f32> {
        if self.playing || clip.looped || clip.end_time.is_nan() || clip.end_time <= 0.0 {
            return None;
        }
        if self.speed * clip.speed < 0.0 {
            (self.time <= 0.0).then_some(clip.end_time)
        } else {
            (self.time >= clip.end_time).then_some(0.0)
        }
    }

    /// Starts a different clip at time zero, preserving playback speed.
    ///
    /// A positive `blend_seconds` blends particle positions from the outgoing clip.
    /// Selecting the current clip leaves playback unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use animatrwr::{AnimationPlayer, ClipTransition};
    /// let mut player = AnimationPlayer {
    ///     clip_name: "idle".into(), time: 0.5, playing: false, speed: 1.0,
    /// };
    /// let mut transition = ClipTransition::default();
    /// player.play_clip(&mut transition, "walk", 0.2);
    /// assert!(player.playing);
    /// assert_eq!(player.time, 0.0);
    /// assert!(transition.outgoing.is_some());
    /// ```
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

/// Blend state paired with an [`AnimationPlayer`].
#[derive(Component, Default, Clone)]
pub struct ClipTransition {
    /// Previous clip, retained until its blend duration elapses.
    pub outgoing: Option<OutgoingClip>,
}

/// Snapshot of the previous player, advanced independently during a cross-fade.
#[derive(Clone)]
pub struct OutgoingClip {
    /// Clip comment or decimal clip index.
    pub clip_name: String,
    /// Position in the clip in seconds.
    pub time: f32,
    /// Whether to advance the clock during updates.
    pub playing: bool,
    /// Playback multiplier applied to the clip speed. Negative values play in reverse.
    pub speed: f32,
    /// Seconds since the transition started.
    pub elapsed: f32,
    /// Total cross-fade duration in seconds.
    pub duration: f32,
}

/// Queued by [`crate::spawn_voxel_character`] until the character is ready or
/// a terminal error replaces this component with [`VoxelSpawnFailed`].
#[derive(Component)]
pub struct PendingVoxelCharacter {
    /// Model to resolve before creating render children.
    pub model: Handle<VoxelModelAsset>,
    /// Animation asset containing the initial clip.
    pub animations: Handle<VoxelAnimationAsset>,
    /// Clip comment or decimal clip index.
    pub clip_name: String,
    /// Initial transform of the skeleton entity.
    pub transform: Transform,
    /// Position in the clip in seconds.
    pub time: f32,
    /// Playback multiplier applied to the clip speed. Negative values play in reverse.
    pub speed: f32,
    /// Whether to advance the clock during updates.
    pub playing: bool,
}

/// A terminal spawn failure. The caller keeps its entity and any custom components.
///
/// Query `Added<VoxelSpawnFailed>` to handle each failure once. The plugin stops
/// polling the assets and leaves disposal of the entity to its owner.
#[derive(Component, Debug)]
pub struct VoxelSpawnFailed {
    /// The failed asset or validation error that prevented spawning.
    pub reason: String,
}

/// Connects a render child to the character driving its material.
#[derive(Component)]
pub struct SkinnedMeshInstance {
    /// Parent entity with [`SkeletonData`].
    pub skeleton: Entity,
    /// Source model used to construct this mesh.
    pub model: Handle<VoxelModelAsset>,
}

pub use crate::plugins::viewer::AnimationViewer;

/// Emitted when playback stops at the forward or reverse boundary of a one-shot clip.
#[derive(Message, Clone, Debug)]
pub struct AnimationFinished {
    /// Character that reached the boundary.
    pub entity: Entity,
    /// Name or numeric alias used by its player.
    pub clip_name: String,
}
