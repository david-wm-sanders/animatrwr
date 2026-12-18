/// Document errors identify the failing source record using zero-based indices.
///
/// Match the variants you can handle and keep a fallback for future validation errors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
#[allow(missing_docs, reason = "Field names mirror the source records")]
pub enum Error {
    #[error("Expected <{expected}> root, found {}", .found.as_deref().unwrap_or("no readable root"))]
    Root {
        expected: &'static str,
        found: Option<String>,
    },
    #[error("{0}")]
    Xml(#[from] quick_xml::DeError),

    #[error("Duplicate skeleton particle id {id}")]
    DuplicateParticle { id: u32 },
    #[error("Stick {stick} references unknown particle {id}")]
    UnknownParticle { stick: usize, id: u32 },
    #[error("Voxel binding group {group} references missing bone/stick {stick}")]
    MissingStick { group: usize, stick: usize },
    #[error("Bone {stick} references missing voxel {voxel} in group {group}")]
    MissingVoxel {
        group: usize,
        stick: usize,
        voxel: usize,
    },

    #[error("Animation '{name}' (clip {clip}) has a non-finite speed or end time")]
    ClipTiming { clip: usize, name: String },
    #[error(
        "Animation '{name}' (clip {clip}) contains a non-finite keyframe time at frame {frame}"
    )]
    FrameTiming {
        clip: usize,
        frame: usize,
        name: String,
    },
    #[error("no clips")]
    NoClips,
    #[error("clip {clip} has no keyframes")]
    NoFrames { clip: usize },
    #[error("clip {clip}, frame {frame} has no particles")]
    NoParticles { clip: usize, frame: usize },
    #[error("clip {clip}, frame {frame} has {count} particles, expected {expected}")]
    ParticleCount {
        clip: usize,
        frame: usize,
        count: usize,
        expected: usize,
    },
}
