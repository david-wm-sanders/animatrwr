use std::fmt;

/// Document errors identify the failing source record using zero-based indices.
#[derive(Debug)]
#[allow(missing_docs, reason = "Field names mirror the source records")]
pub enum Error {
    Root {
        expected: &'static str,
        found: Option<String>,
    },
    Xml(quick_xml::DeError),
    DuplicateParticle {
        id: u32,
    },
    UnknownParticle {
        stick: usize,
        id: u32,
    },
    MissingStick {
        group: usize,
        stick: usize,
    },
    MissingVoxel {
        group: usize,
        stick: usize,
        voxel: usize,
    },
    ClipTiming {
        clip: usize,
        name: String,
    },
    FrameTiming {
        clip: usize,
        frame: usize,
        name: String,
    },
    NoClips,
    NoFrames {
        clip: usize,
    },
    NoParticles {
        clip: usize,
        frame: usize,
    },
    ParticleCount {
        clip: usize,
        frame: usize,
        count: usize,
        expected: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root { expected, found } => write!(
                f,
                "Expected <{expected}> root, found {}",
                found.as_deref().unwrap_or("no readable root")
            ),
            Self::Xml(error) => error.fmt(f),
            Self::DuplicateParticle { id } => write!(f, "Duplicate skeleton particle id {id}"),
            Self::UnknownParticle { stick, id } => {
                write!(f, "Stick {stick} references unknown particle {id}")
            }
            Self::MissingStick { group, stick } => write!(
                f,
                "Voxel binding group {group} references missing bone/stick {stick}"
            ),
            Self::MissingVoxel {
                group,
                stick,
                voxel,
            } => write!(
                f,
                "Bone {stick} references missing voxel {voxel} in group {group}"
            ),
            Self::ClipTiming { clip, name } => write!(
                f,
                "Animation '{name}' (clip {clip}) has a non-finite speed or end time"
            ),
            Self::FrameTiming { clip, frame, name } => write!(
                f,
                "Animation '{name}' (clip {clip}) contains a non-finite keyframe time at frame {frame}"
            ),
            Self::NoClips => f.write_str("no clips"),
            Self::NoFrames { clip } => write!(f, "clip {clip} has no keyframes"),
            Self::NoParticles { clip, frame } => {
                write!(f, "clip {clip}, frame {frame} has no particles")
            }
            Self::ParticleCount {
                clip,
                frame,
                count,
                expected,
            } => write!(
                f,
                "clip {clip}, frame {frame} has {count} particles, expected {expected}"
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Xml(error) => Some(error),
            _ => None,
        }
    }
}
