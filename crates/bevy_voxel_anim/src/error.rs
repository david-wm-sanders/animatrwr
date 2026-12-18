//! Typed failures for character preparation, playback settings and capture.
use bevy::asset::AssetLoadError;
use std::sync::Arc;
use thiserror::Error;

/// Terminal reason attached to [`crate::components::VoxelSpawnFailed`].
/// A pending asset has no failure until its loader reports one.
#[derive(Clone, Debug, Error)]
#[non_exhaustive]
pub enum VoxelSpawnError {
    /// The model reader or loader failed.
    #[error("Model load failed: {0}")]
    ModelLoad(#[source] Arc<AssetLoadError>),
    /// The animation reader or loader failed.
    #[error("Animation load failed: {0}")]
    AnimationLoad(#[source] Arc<AssetLoadError>),
    /// The model has no bound points to draw.
    #[error("Model contains no renderable voxels")]
    EmptyModel,
    /// The requested name or numeric alias has no corresponding clip.
    #[error("Animation clip '{0}' was not found")]
    ClipNotFound(String),
    /// A directly constructed model refers to an unsupported stick.
    #[error("Voxel {index} references bone {bone} but the model has {supported} supported sticks")]
    InvalidBone {
        /// Index in the model's retained point array.
        index: usize,
        /// Requested stick index.
        bone: u32,
        /// Number of sticks available to the renderer.
        supported: usize,
    },
    /// The point pool or pose table could not accommodate the character.
    #[error("{0}")]
    Allocation(#[from] AllocationError),
}

/// Failure to reserve storage for a character or its shared geometry.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum AllocationError {
    /// No free pose slot remains at the effective device limit.
    #[error("Pose table full ({limit} character slots)")]
    PoseTableFull {
        /// Maximum simultaneous character poses.
        limit: u32,
    },
    /// Empty point ranges cannot back a billboard draw.
    #[error("Cannot allocate an empty point range")]
    EmptyRange,
    /// A single model must fit on one page.
    #[error("Cannot allocate {requested} voxel points on a page of up to {limit} records")]
    PointPageLimit {
        /// Requested number of points.
        requested: usize,
        /// Maximum number of points per page.
        limit: u32,
    },
    /// Allocation identities cannot be reused while draws may still reference them.
    #[error("Point allocation counter exhausted")]
    CounterExhausted,
    /// The exclusive end of the point range cannot be represented.
    #[error("Point range overflow")]
    RangeOverflow,
    /// The storage buffer disappeared before a page could grow.
    #[error("Missing point storage page")]
    MissingPage,
}

/// Invalid local transport transition angles, in degrees.
#[derive(Debug, Error, PartialEq)]
#[error("expected finite angles with 0 <= low < high <= 180 degrees")]
pub struct TransportRangeError {
    /// Supplied lower angle.
    pub low: f32,
    /// Supplied upper angle.
    pub high: f32,
}

/// Invalid billboard dimensions before rounding to the GPU representation.
#[derive(Debug, Error, PartialEq)]
#[non_exhaustive]
pub enum BillboardError {
    /// The main or expanded outline width is non-positive or non-finite.
    #[error("Invalid billboard width")]
    InvalidWidth(f32),
    /// The outline depth offset is not finite.
    #[error("Non-finite outline depth offset")]
    InvalidDepthOffset(f32),
}

/// A live character could not supply a single consistent frozen draw.
#[derive(Debug, Error, PartialEq)]
#[non_exhaustive]
pub enum SnapshotError {
    /// No complete billboard child was found.
    #[error("Missing billboard draw")]
    MissingDraw,
    /// Multiple children supplied complete draws.
    #[error("Duplicate billboard draw")]
    DuplicateDraw,
    /// The draw and its allocation disagree.
    #[error("Inconsistent billboard point counts")]
    PointCountMismatch {
        /// Points requested by the draw.
        draw: usize,
        /// Points in the leased range.
        allocated: usize,
    },
    /// The requested row is absent from the pose buffer.
    #[error("Missing billboard pose")]
    MissingPose(u32),
    /// The renderer would skip this draw.
    #[error("{0}")]
    Billboard(#[from] BillboardError),
}

/// Failure to compute the world-space corners for camera framing.
#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum BoundsError {
    /// No bone has a bound point.
    #[error("Cannot frame a character without voxel bounds")]
    Empty,
    /// The given bone's skin matrix contains a non-finite value.
    #[error("Non-finite skin matrix for bone {0}")]
    NonFiniteSkin(usize),
    /// A transformed corner for the given bone is non-finite.
    #[error("Non-finite world-space voxel bounds for bone {0}")]
    NonFiniteWorld(usize),
}
