//! Character components, pose data and playback messages.
//! Each character owns its player and asset handles. When rendering, its billboard child
//! refers back to the [`SkeletonData`] through [`SkinnedBillboard`].
use bevy::prelude::*;

use bevy_rwr_assets::{AnimationClip, MAX_BONES, VoxelAnimationAsset, VoxelModelAsset};

/// Controls when a character root needs a fresh pose. Its clip clocks, blends
/// and [completion messages](AnimationFinished) always advance normally.
///
/// A missing policy is equivalent to [`Always`](Self::Always). Standalone
/// playback and renderers without reliable current camera bounds also evaluate
/// every changed pose. Visibility policies permit reuse of the previous pose
/// only after the character has been excluded from every relevant camera.
/// When opting in, finish camera, transform, draw style and playback edits
/// before [`crate::VoxelAnimSet::Animate`]. Use [`Always`](Self::Always) for
/// hosts that move cameras or characters later in the same frame.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub enum PoseEvaluationPolicy {
    /// Keep poses current for gameplay, attachments, debug draws and capture.
    #[default]
    Always,
    /// Allow stale poses outside all padded camera frusta.
    WhenVisible,
    /// Also keep poses current near any relevant camera, even behind it.
    WhenVisibleOrNearby {
        /// Radius in world units. Invalid or negative radii force evaluation.
        radius: f32,
    },
}

/// The most recently evaluated pose in model space.
///
/// With a visibility-based [`PoseEvaluationPolicy`], this can lag behind the
/// player's clock while off camera. For a fresh pose, set the root's policy to
/// [`PoseEvaluationPolicy::Always`] before [`crate::VoxelAnimSet::Animate`]
/// and read the pose after that set. The clip and model must be available.
#[derive(Component, Clone, Debug)]
#[require(crate::animation::PoseState)]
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
    /// Return the starting boundary if a paused one-shot has reached its endpoint.
    pub fn finished_clip_restart_time(&self, clip: &AnimationClip) -> Option<f32> {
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
    /// use bevy_voxel_anim::prelude::{AnimationPlayer, ClipTransition};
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
    /// Model supplying the skeleton and, when rendering, the voxel geometry.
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
    /// The load, validation or allocation error that prevented spawning.
    pub reason: crate::VoxelSpawnError,
}

/// Connects a live render child to the character driving its pose.
#[derive(Component)]
pub struct SkinnedBillboard {
    /// Parent entity with [`SkeletonData`].
    pub skeleton: Entity,
    /// Source model used to build the point buffer.
    pub model: Handle<VoxelModelAsset>,
}

/// Compatibility name for the live billboard child component.
pub use SkinnedBillboard as SkinnedMeshInstance;

/// Emitted when playback stops at the forward or reverse boundary of a one-shot clip.
///
/// Read this buffered message in `Update` after [`crate::VoxelAnimSet::Animate`].
/// A stopped player emits nothing on subsequent updates. Loop wraps and the
/// outgoing side of a cross-fade also produce no completion message.
/// If the reader needs the terminal pose, use [`PoseEvaluationPolicy::Always`]
/// before the finishing update. Deferred characters still emit this message on time.
///
/// # Example
///
/// Save the evaluated pose when a character finishes. Another system may have
/// removed the character by the time a reader runs.
///
/// ```
/// use bevy::prelude::*;
/// use bevy_voxel_anim::prelude::{AnimationFinished, SkeletonData, VoxelAnimSet, VoxelPlaybackPlugin};
///
/// #[derive(Resource, Default)]
/// struct LastPose(Option<SkeletonData>);
///
/// fn save_pose(
///     mut finished: MessageReader<AnimationFinished>,
///     poses: Query<&SkeletonData>,
///     mut last: ResMut<LastPose>,
/// ) {
///     for message in finished.read() {
///         if let Ok(pose) = poses.get(message.entity) {
///             last.0 = Some(pose.clone());
///         }
///     }
/// }
///
/// App::new()
///     .add_plugins((MinimalPlugins, AssetPlugin::default(), VoxelPlaybackPlugin))
///     .init_resource::<LastPose>()
///     .add_systems(Update, save_pose.after(VoxelAnimSet::Animate))
///     .update();
/// ```
#[derive(Message, Clone, Debug)]
pub struct AnimationFinished {
    /// Character that reached the boundary.
    pub entity: Entity,
    /// Name or numeric alias used by its player.
    pub clip_name: String,
}

/// Opt a 4× MSAA camera into proximity fading. The character and its outlines
/// normally fade from hidden at 15 world units to opaque at 30. Unit-scale
/// models extending past 15 along bind +Z shift up to 20–40 automatically.
/// Add [`crate::VoxelCameraFadeRange`] to set fixed distances for this camera.
/// Other cameras and snapshot captures remain independent.
///
/// For simultaneous fades on a full-target HDR Standard or raster camera,
/// install [`bevy_msaa_oit::MsaaOitPlugin`] once and add [`bevy_msaa_oit::MsaaOit`]
/// to that camera. Each character contributes only its nearest surface per
/// sample. With no participating mesh, a single fade skips the shared resolve.
/// Check [`crate::VoxelRenderStatus`] for fallback when storage is insufficient.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct VoxelCameraFade;

/// Prepare private billboard fade pipelines before a live toggle.
/// This alone never changes opacity, schedules ordered blending or reserves
/// surface textures. Pipeline creation is asynchronous.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PrewarmVoxelCameraFade;

/// Fade the visible surface of one character in this camera only.
///
/// Insert on a full-viewport `Camera3d` with 4× MSAA and compute/direct
/// or CPU-counted indirect rendering. Camera proximity multiplies this effect.
/// Remove to return to ordinary opaque rendering. Invalid parameters, missing
/// characters and unsupported views leave the ordinary draw in place.
/// Playback, timing and easing are controlled by the host.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct VoxelSurfaceOpacity {
    /// Root returned by [`spawn_voxel_character`](crate::spawn_voxel_character).
    #[entities]
    pub character: Entity,
    /// Applied once per winning sample, including the outline.
    pub fade: SurfaceFade,
}

impl VoxelSurfaceOpacity {
    /// Multiply the authored surface alpha by a value in `0..=1`.
    pub const fn uniform(character: Entity, opacity: f32) -> Self {
        Self {
            character,
            fade: SurfaceFade::Uniform(opacity),
        }
    }
}

/// Opacity of an already posed character. All parameters must be finite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceFade {
    /// Constant multiplier in `0..=1`.
    Uniform(f32),
    /// Sweep upwards in posed model space. Keep the height limits fixed
    /// during motion to avoid shifting the band when a character lifts a foot.
    Sweep {
        /// Increase from 0 (hidden) to 1 (revealed), or decrease to reverse.
        progress: f32,
        /// Lower Y limit in local units.
        bottom: f32,
        /// Upper Y limit, strictly above `bottom`.
        top: f32,
        /// Positive transition width in local units, e.g. `3.0 * (top - bottom)`.
        width: f32,
        /// Extra travel below and above the limits in local units, at least zero.
        padding: f32,
    },
}
