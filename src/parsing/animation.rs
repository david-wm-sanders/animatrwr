//! Deserialize animation clips and index both named and numeric aliases.
use bevy::prelude::*;
use quick_xml::de::from_str;
use std::collections::HashMap;
use std::io::{Error, ErrorKind};
use crate::assets::{AnimationClip, Keyframe, VoxelAnimationAsset};
use super::AnimationsXml;

/// Parses clips in file order and sorts each clip's keyframes by time.
///
/// # Errors
///
/// Returns invalid data for malformed XML or non-finite speeds and timestamps.
pub fn parse_animation_asset(xml_data: &str) -> Result<VoxelAnimationAsset, Error> {
    let anim_xml: AnimationsXml =
        from_str(xml_data).map_err(|error| Error::new(ErrorKind::InvalidData, error))?;

    let mut clips = Vec::new();
    let mut name_to_index = HashMap::new();

    for (idx, anim) in anim_xml.animations.into_iter().enumerate() {
        if !anim.speed.is_finite() || !anim.end.is_finite() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!(
                    "Animation '{}' has a non-finite speed or end time",
                    anim.comment
                ),
            ));
        }

        let mut keyframes: Vec<Keyframe> = anim
            .frames
            .into_iter()
            .map(|frame| Keyframe {
                time: frame.time,
                positions: frame
                    .positions
                    .into_iter()
                    .map(|pos| Vec3::new(pos.x, pos.y, pos.z))
                    .collect(),
            })
            .collect();
        if keyframes.iter().any(|frame| !frame.time.is_finite()) {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!(
                    "Animation '{}' contains a non-finite keyframe time",
                    anim.comment
                ),
            ));
        }
        keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));

        let clip = AnimationClip {
            looped: anim.looped == 1,
            end_time: anim.end,
            speed: anim.speed,
            keyframes,
        };

        name_to_index.insert(anim.comment, idx);
        name_to_index.insert(idx.to_string(), idx);
        clips.push(clip);
    }

    info!("Loaded {} animations", &clips.len());

    Ok(VoxelAnimationAsset {
        clips,
        name_to_index,
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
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
        assert!(parse_animation_asset(&xml.replace("1.5", "NaN")).is_err());
        assert!(parse_animation_asset("<animations>").is_err());
    }
}
