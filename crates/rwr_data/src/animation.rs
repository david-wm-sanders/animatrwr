use crate::{Error, Model, xml::AnimationsXml};
use std::collections::HashMap;

/// Clips in source order with the game's name and decimal index aliases.
#[derive(Debug)]
pub struct AnimationSet {
    /// Ordered clips.
    pub clips: Vec<Clip>,
    /// Later aliases replace earlier aliases with the same spelling.
    pub name_to_index: HashMap<String, usize>,
}

/// One action with finite timing data.
#[derive(Debug)]
pub struct Clip {
    /// Original comment, even if another alias shadows it.
    pub name: String,
    /// Whether playback loops.
    pub looped: bool,
    /// Authored duration in seconds.
    pub end_time: f32,
    /// Authored playback multiplier.
    pub speed: f32,
    /// Stable ascending time order.
    pub keyframes: Vec<Frame>,
}

/// One timed pose.
#[derive(Debug)]
pub struct Frame {
    /// Timestamp in seconds.
    pub time: f32,
    /// XYZ positions in model particle order.
    pub positions: Vec<[f32; 3]>,
}

impl AnimationsXml {
    /// Read the source document in authored order.
    pub fn from_xml(text: &str) -> Result<Self, Error> {
        crate::decode(text, "animations")
    }

    /// Validate timing and a common frame size for the whole file.
    pub fn validate(self) -> Result<AnimationSet, Error> {
        let set = self.validate_timing()?;
        set.required_particles()?;
        Ok(set)
    }

    /// Validate timing alone when the consumer checks frame sizes at selection time.
    pub fn validate_timing(self) -> Result<AnimationSet, Error> {
        let mut clips = Vec::with_capacity(self.animations.len());
        let mut name_to_index = HashMap::new();
        for (clip, action) in self.animations.into_iter().enumerate() {
            let name = action.comment;
            if !action.end.is_finite() || !action.speed.is_finite() {
                return Err(Error::ClipTiming { clip, name });
            }
            let mut keyframes = Vec::with_capacity(action.frames.len());
            for (frame, pose) in action.frames.into_iter().enumerate() {
                if !pose.time.is_finite() {
                    return Err(Error::FrameTiming { clip, frame, name });
                }
                keyframes.push(Frame {
                    time: pose.time,
                    positions: pose
                        .positions
                        .into_iter()
                        .map(|p| [p.x, p.y, p.z])
                        .collect(),
                });
            }
            keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
            name_to_index.insert(name.clone(), clip);
            name_to_index.insert(clip.to_string(), clip);
            clips.push(Clip {
                name,
                looped: action.looped == 1,
                end_time: action.end,
                speed: action.speed,
                keyframes,
            });
        }
        Ok(AnimationSet {
            clips,
            name_to_index,
        })
    }
}

impl AnimationSet {
    /// Decode and validate all clips.
    pub fn from_xml(text: &str) -> Result<Self, Error> {
        AnimationsXml::from_xml(text)?.validate()
    }
    /// Check every frame and return its shared particle count.
    pub fn required_particles(&self) -> Result<usize, Error> {
        required_particles(
            self.clips
                .iter()
                .map(|c| c.keyframes.iter().map(|f| f.positions.len())),
        )
    }
    /// Check the model against the shared frame size.
    pub fn compatible_with(&self, model: &Model) -> Result<bool, Error> {
        Ok(self.required_particles()? == model.particles.len())
    }
}

/// Validate per-clip sequences of frame sizes, including already converted data.
pub fn required_particles(
    clips: impl IntoIterator<Item = impl IntoIterator<Item = usize>>,
) -> Result<usize, Error> {
    let mut expected = None;
    for (clip, frames) in clips.into_iter().enumerate() {
        let mut sizes = frames.into_iter().peekable();
        if sizes.peek().is_none() {
            return Err(Error::NoFrames { clip });
        }
        for (frame, count) in sizes.enumerate() {
            if count == 0 {
                return Err(Error::NoParticles { clip, frame });
            }
            let required = *expected.get_or_insert(count);
            if count != required {
                return Err(Error::ParticleCount {
                    clip,
                    frame,
                    count,
                    expected: required,
                });
            }
        }
    }
    expected.ok_or(Error::NoClips)
}
