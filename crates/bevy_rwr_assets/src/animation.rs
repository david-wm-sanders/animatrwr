//! Deserialize animation clips and index both named and numeric aliases.
use crate::{AnimationClip, Keyframe, VoxelAnimationAsset};
use bevy::prelude::*;
use rwr_data::xml::AnimationsXml;

/// Parses clips in file order and sorts each clip's keyframes by time.
///
/// # Errors
///
/// Returns the original XML or timing error. Frame sizes are checked at selection time.
pub fn parse_animation_asset(xml_data: &str) -> Result<VoxelAnimationAsset, rwr_data::Error> {
    let set = AnimationsXml::from_xml(xml_data)?.validate_timing()?;
    Ok(set.into())
}

impl From<rwr_data::AnimationSet> for VoxelAnimationAsset {
    fn from(set: rwr_data::AnimationSet) -> Self {
        let name_to_index = set.name_to_index;
        let clips: Vec<_> = set
            .clips
            .into_iter()
            .map(|clip| AnimationClip {
                looped: clip.looped,
                end_time: clip.end_time,
                speed: clip.speed,
                keyframes: clip
                    .keyframes
                    .into_iter()
                    .map(|frame| Keyframe {
                        time: frame.time,
                        positions: frame.positions.into_iter().map(Vec3::from_array).collect(),
                    })
                    .collect(),
            })
            .collect();
        info!("Loaded {} animations", &clips.len());

        Self {
            clips,
            name_to_index,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "The authored and default speeds are exactly representable"
    )]
    fn sorts_frames_and_preserves_speed_and_aliases() {
        let xml = r#"<animations><animation comment="walk" end="1" loop="1" speed="1.5">
            <frame time="0.5"><position x="1" y="0" z="0"/></frame>
            <frame time="0"><position x="0" y="0" z="0"/></frame>
        </animation></animations>"#;
        let asset = parse_animation_asset(xml).unwrap();
        assert_eq!(asset.name_to_index["walk"], asset.name_to_index["0"]);
        assert_eq!(asset.clips[0].speed, 1.5);
        assert_eq!(asset.clips[0].keyframes[0].positions, [Vec3::ZERO]);
        let default_speed = parse_animation_asset(&xml.replace("speed=\"1.5\"", "")).unwrap();
        assert_eq!(default_speed.clips[0].speed, 1.);
        assert!(matches!(
            parse_animation_asset(&xml.replace("1.5", "NaN")),
            Err(rwr_data::Error::ClipTiming { clip: 0, name }) if name == "walk"
        ));
        assert!(matches!(
            parse_animation_asset("<animations>"),
            Err(rwr_data::Error::Xml(_))
        ));
    }
}
