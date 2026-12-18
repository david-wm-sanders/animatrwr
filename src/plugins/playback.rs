//! Playback seconds have the same meaning in the viewer and in a photograph.
use bevy_rwr_assets::AnimationClip;

#[derive(Debug, thiserror::Error)]
pub(super) enum PoseError {
    #[error("Selected animation has no keyframes")]
    Empty,
    #[error("Playback sampling requires a positive animation speed, got {0}")]
    Speed(f32),
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Wrap or clamp in f64 before returning to the player's f32 clip clock"
)]
pub(super) fn pose_time(clip: &AnimationClip, seconds: f32) -> Result<f32, PoseError> {
    if clip.keyframes.is_empty() {
        return Err(PoseError::Empty);
    }
    if clip.keyframes.len() == 1 || clip.end_time <= 0. || seconds == 0. {
        return Ok(0.);
    }
    if !clip.speed.is_finite() || clip.speed <= 0. {
        return Err(PoseError::Speed(clip.speed));
    }
    let time = f64::from(seconds) * f64::from(clip.speed);
    let end = f64::from(clip.end_time);
    Ok(if clip.looped {
        time.rem_euclid(end)
    } else {
        time.min(end)
    } as f32)
}
