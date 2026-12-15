use super::{PhotoRequest, Sampling};
use bevy::prelude::Resource;
use bevy_rwr_assets::AnimationClip;
use std::path::PathBuf;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::Vec3;
    use bevy_rwr_assets::Keyframe;

    fn clip(looped: bool) -> AnimationClip {
        AnimationClip {
            looped,
            speed: 2.,
            end_time: 1.,
            keyframes: [0., 0.25, 1.]
                .into_iter()
                .map(|time| Keyframe {
                    time,
                    positions: vec![Vec3::X * time],
                })
                .collect(),
        }
    }

    #[test]
    fn playback_wraps_or_clamps_and_fps_excludes_the_loop_seam() {
        let rate = Sampling::Sequence { fps: Some(5.) };
        assert_eq!(
            sample_times(&clip(true), &Sampling::Pose(0.625)).unwrap(),
            [0.25]
        );
        assert_eq!(
            sample_times(&clip(false), &Sampling::Pose(0.625)).unwrap(),
            [1.]
        );
        assert_eq!(sample_times(&clip(true), &rate).unwrap(), [0., 0.4, 0.8]);
        assert_eq!(
            sample_times(&clip(false), &rate).unwrap(),
            [0., 0.4, 0.8, 1.]
        );
        let mut held = clip(false);
        held.keyframes[2].time = 0.4;
        assert_eq!(sample_times(&held, &rate).unwrap(), [0., 1.]);
    }

    #[test]
    fn authored_frames_only_drop_a_repeated_loop_endpoint() {
        let mut animation = clip(true);
        let keys = Sampling::Sequence { fps: None };
        assert_eq!(sample_times(&animation, &keys).unwrap(), [0., 0.25, 1.]);
        animation.keyframes[2].positions[0] = Vec3::ZERO;
        assert_eq!(sample_times(&animation, &keys).unwrap(), [0., 0.25]);
        animation.looped = false;
        assert_eq!(sample_times(&animation, &keys).unwrap(), [0., 0.25, 1.]);
    }

    #[test]
    fn static_clips_and_unsupported_rates() {
        let rate = Sampling::Sequence { fps: Some(30.) };
        let mut animation = clip(false);
        assert!(
            sample_times(
                &animation,
                &Sampling::Sequence {
                    fps: Some(f32::MAX)
                }
            )
            .is_err()
        );
        animation.speed = 0.;
        assert!(sample_times(&animation, &rate).is_err());
        assert!(sample_times(&animation, &Sampling::Sequence { fps: None }).is_ok());
        animation.end_time = 0.;
        assert_eq!(sample_times(&animation, &rate).unwrap(), [0.]);
        animation.end_time = 1.;
        animation.keyframes.truncate(1);
        assert_eq!(sample_times(&animation, &rate).unwrap(), [0.]);
        animation.keyframes.clear();
        assert!(sample_times(&animation, &rate).is_err());
    }
}

#[derive(Resource)]
pub(super) struct Frames {
    pub times: Vec<f32>,
    pub index: usize,
}

impl Frames {
    pub fn new(clip: &AnimationClip, request: &PhotoRequest) -> Result<Self, String> {
        let times = sample_times(clip, &request.sampling)?;
        if matches!(request.sampling, Sampling::Sequence { .. }) && request.output.exists() {
            for i in 0..times.len() {
                let path = output_path(request, i);
                if path.is_dir()
                    || (!request.overwrite && path.try_exists().map_err(|e| e.to_string())?)
                {
                    return Err(format!(
                        "Cannot replace '{}'. Choose another directory or use --overwrite for files",
                        path.display()
                    ));
                }
            }
        }
        Ok(Self { times, index: 0 })
    }
}

pub(super) fn output_path(request: &PhotoRequest, index: usize) -> PathBuf {
    match request.sampling {
        Sampling::Pose(_) => request.output.clone(),
        Sampling::Sequence { .. } => request.output.join(format!("{:04}.png", index + 1)),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Playback uses f32 timestamps after calculating each sample in f64"
)]
fn playback_time(seconds: f64) -> f32 {
    seconds as f32
}

fn sample_times(clip: &AnimationClip, sampling: &Sampling) -> Result<Vec<f32>, String> {
    let keys = &clip.keyframes;
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return Err("Selected animation has no keyframes".into());
    };
    let end = clip.end_time;
    if keys.len() == 1 || end <= 0. {
        return Ok(vec![0.]);
    }
    if matches!(sampling, Sampling::Pose(0.)) {
        return Ok(vec![0.]);
    }
    if !matches!(sampling, Sampling::Sequence { fps: None })
        && (!clip.speed.is_finite() || clip.speed <= 0.)
    {
        return Err(format!(
            "Playback sampling requires a positive animation speed, got {}. Use --sequence without --fps for authored frames",
            clip.speed
        ));
    }
    match *sampling {
        Sampling::Pose(seconds) => {
            let time = f64::from(seconds) * f64::from(clip.speed);
            let time = if clip.looped {
                time.rem_euclid(end.into())
            } else {
                time.min(end.into())
            };
            Ok(vec![playback_time(time)])
        }
        Sampling::Sequence { fps: Some(rate) } => {
            let interval = f64::from(clip.speed) / f64::from(rate);
            // The viewer holds the final key until end_time on a one-shot.
            // Export that pose once, even when the hold spans several ticks.
            let stop = if clip.looped {
                end
            } else {
                end.min(last.time.max(0.))
            };
            let count = (f64::from(stop) / interval).ceil();
            let max_frames = 1_u32 << f32::MANTISSA_DIGITS;
            if !interval.is_finite()
                || interval <= 0.
                || !(0.0..=f64::from(max_frames)).contains(&count)
            {
                return Err("Frame rate exceeds clip timestamp precision. Reduce --fps".into());
            }
            let mut times = Vec::new();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "The ceiling is integral and bounded by 0..=2^24 above"
            )]
            let frame_count = count as u32;
            for index in 0..frame_count {
                let time = playback_time(f64::from(index) * interval);
                if time >= stop {
                    break;
                }
                times.push(time);
            }
            if !clip.looped {
                times.push(end);
            }
            Ok(times)
        }
        Sampling::Sequence { fps: None } => {
            let mut times: Vec<_> = keys.iter().map(|key| key.time).collect();
            #[expect(
                clippy::float_cmp,
                reason = "Only an exact authored endpoint duplicates the loop seam"
            )]
            let duplicate = clip.looped
                && first.time == 0.
                && last.time == end
                && last.positions == first.positions;
            if duplicate {
                times.pop();
            }
            Ok(times)
        }
    }
}
