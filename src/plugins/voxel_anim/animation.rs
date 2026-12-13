//! Clip sampling and cross-fades in particle space, followed by rigid bone transforms.
use crate::assets::*;
use crate::components::*;
use bevy::prelude::*;

pub(super) fn animate_skeletons(
    time: Res<Time>,
    models: Res<Assets<VoxelModelAsset>>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut finished: MessageWriter<AnimationFinished>,
    mut query: Query<(
        Entity,
        &mut SkeletonData,
        &mut AnimationPlayer,
        &AnimationSet,
        &VoxelModelRef,
        &mut ClipTransition,
    )>,
) {
    for (entity, mut skeleton, mut player, animation_set, model_ref, mut transition) in &mut query {
        let Some(animation) = animations.get(&animation_set.0) else {
            continue;
        };
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        let Some(&clip_idx) = animation.name_to_index.get(&player.clip_name) else {
            continue;
        };
        let clip = &animation.clips[clip_idx];
        if clip.keyframes.is_empty() {
            continue;
        }

        let completed = {
            let player = &mut *player;
            advance_clip(
                &mut player.time,
                &mut player.playing,
                player.speed,
                clip,
                time.delta_secs(),
            )
        };
        if completed {
            finished.write(AnimationFinished {
                entity,
                clip_name: player.clip_name.clone(),
            });
        }

        let Some((frame0, frame1, fraction)) = sample_clip(clip, player.time) else {
            continue;
        };
        if let Some(outgoing) = transition.outgoing.as_mut() {
            outgoing.elapsed += time.delta_secs();
            if let Some(&old_idx) = animation.name_to_index.get(&outgoing.clip_name) {
                let old_clip = &animation.clips[old_idx];
                advance_clip(
                    &mut outgoing.time,
                    &mut outgoing.playing,
                    outgoing.speed,
                    old_clip,
                    time.delta_secs(),
                );
                if let Some((old0, old1, old_fraction)) = sample_clip(old_clip, outgoing.time) {
                    let amount = (outgoing.elapsed / outgoing.duration).clamp(0.0, 1.0);
                    update_bones_blended(
                        &mut skeleton,
                        (old0, old1, old_fraction),
                        (frame0, frame1, fraction),
                        amount,
                        model,
                    );
                    if amount >= 1.0 {
                        transition.outgoing = None;
                    }
                    continue;
                }
            }
            transition.outgoing = None;
        }
        let pose = (frame0, frame1, fraction);
        update_bones_blended(&mut skeleton, pose, pose, 1.0, model);
    }
}

/// Advance in clip seconds, wrapping in either direction. Return true on
/// completion so the caller emits one message and leaves the player paused.
fn advance_clip(
    time: &mut f32,
    playing: &mut bool,
    speed: f32,
    clip: &AnimationClip,
    delta: f32,
) -> bool {
    if !*playing {
        *time = time.clamp(0.0, clip.end_time.max(0.0));
        return false;
    }
    let step = delta * speed * clip.speed;
    if clip.looped && clip.end_time > 0.0 {
        *time = (*time + step).rem_euclid(clip.end_time);
        false
    } else if clip.end_time > 0.0 {
        let next = *time + step;
        let done = if step >= 0.0 {
            next >= clip.end_time
        } else {
            next <= 0.0
        };
        *time = next.clamp(0.0, clip.end_time);
        if done {
            *playing = false;
        }
        done
    } else {
        *time = (*time + step).max(0.0);
        false
    }
}

/// Return the surrounding frames and interpolation fraction. Looping clips
/// can interpolate across the seam when the first or last key leaves a gap.
pub(crate) fn sample_clip(clip: &AnimationClip, time: f32) -> Option<(&Keyframe, &Keyframe, f32)> {
    let frames = &clip.keyframes;
    if frames.is_empty() {
        return None;
    }
    let after = frames.partition_point(|frame| frame.time <= time);
    Some(if frames.len() == 1 {
        (&frames[0], &frames[0], 0.0)
    } else if after == 0 {
        if clip.looped && clip.end_time > 0.0 {
            let last = frames.last()?;
            let first = &frames[0];
            let span = (clip.end_time - last.time + first.time).max(1e-6);
            let elapsed = clip.end_time - last.time + time;
            (last, first, (elapsed / span).clamp(0.0, 1.0))
        } else {
            (&frames[0], &frames[0], 0.0)
        }
    } else if after < frames.len() {
        let a = &frames[after - 1];
        let b = &frames[after];
        let span = (b.time - a.time).max(1e-6);
        (a, b, ((time - a.time) / span).clamp(0.0, 1.0))
    } else if clip.looped && clip.end_time > frames.last()?.time {
        let last = frames.last()?;
        let first = &frames[0];
        let span = (clip.end_time - last.time + first.time).max(1e-6);
        (last, first, ((time - last.time) / span).clamp(0.0, 1.0))
    } else {
        let last = frames.last()?;
        (last, last, 0.0)
    })
}

/// Interpolate particle positions before deriving rotations. Each bone
/// translates its rest origin to zero before rotating and moving into pose.
fn update_bones_blended(
    skeleton: &mut SkeletonData,
    outgoing: (&Keyframe, &Keyframe, f32),
    incoming: (&Keyframe, &Keyframe, f32),
    amount: f32,
    model: &VoxelModelAsset,
) {
    let (old0, old1, old_fraction) = outgoing;
    let (new0, new1, new_fraction) = incoming;
    if old0.positions.len() != model.particle_count
        || old1.positions.len() != model.particle_count
        || new0.positions.len() != model.particle_count
        || new1.positions.len() != model.particle_count
    {
        error_once!("Animation frame positions do not match the model particle count");
        return;
    }
    for (bone, &(a, b)) in model.stick_particle_indices.iter().enumerate() {
        let old_a = old0.positions[a].lerp(old1.positions[a], old_fraction);
        let old_b = old0.positions[b].lerp(old1.positions[b], old_fraction);
        let new_a = new0.positions[a].lerp(new1.positions[a], new_fraction);
        let new_b = new0.positions[b].lerp(new1.positions[b], new_fraction);
        let pos_a = old_a.lerp(new_a, amount);
        let pos_b = old_b.lerp(new_b, amount);
        let rest = model.bone_rest_dirs[bone];
        let direction = (pos_b - pos_a).try_normalize().unwrap_or(rest);
        let rest_axis = model.bone_rest_axes[bone];
        let animated_reference = model.bone_reference_indices[bone]
            .and_then(|reference| model.stick_particle_indices.get(reference))
            .map(|&(reference_a, reference_b)| {
                let old_reference_a =
                    old0.positions[reference_a].lerp(old1.positions[reference_a], old_fraction);
                let old_reference_b =
                    old0.positions[reference_b].lerp(old1.positions[reference_b], old_fraction);
                let new_reference_a =
                    new0.positions[reference_a].lerp(new1.positions[reference_a], new_fraction);
                let new_reference_b =
                    new0.positions[reference_b].lerp(new1.positions[reference_b], new_fraction);
                let old_reference = old_reference_b - old_reference_a;
                let new_reference = new_reference_b - new_reference_a;
                old_reference.lerp(new_reference, amount)
            });
        let rotation =
            crate::skeleton::bone_rotation(rest, rest_axis, direction, animated_reference);
        skeleton.bone_matrices[bone] = Mat4::from_translation(pos_a) * Mat4::from_quat(rotation);
        skeleton.skin_matrices[bone] =
            skeleton.bone_matrices[bone] * model.inverse_bind_poses[bone];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_in_both_directions_and_clamps_at_completion() {
        let mut clip = AnimationClip {
            looped: true,
            end_time: 1.,
            speed: 2.,
            keyframes: vec![],
        };
        let (mut time, mut playing) = (0.75, true);
        assert!(!advance_clip(&mut time, &mut playing, 0.5, &clip, 0.5));
        assert_eq!(time, 0.25);
        assert!(!advance_clip(&mut time, &mut playing, -1., &clip, 0.25));
        assert_eq!(time, 0.75);
        clip.looped = false;
        assert!(advance_clip(&mut time, &mut playing, -1., &clip, 0.5));
        assert_eq!((time, playing), (0., false));
        assert!(!advance_clip(&mut time, &mut playing, 1., &clip, 0.5));
        assert_eq!(time, 0.);
    }

    #[test]
    fn samples_loop_seam_and_single_frame() {
        let mut clip = AnimationClip {
            looped: true,
            end_time: 1.,
            speed: 1.,
            keyframes: [0.25, 0.75]
                .map(|time| Keyframe {
                    time,
                    positions: vec![],
                })
                .into(),
        };
        let (a, b, t) = sample_clip(&clip, 0.).unwrap();
        assert_eq!((a.time, b.time, t), (0.75, 0.25, 0.5));
        clip.keyframes.pop();
        let (a, b, t) = sample_clip(&clip, 0.9).unwrap();
        assert_eq!((a.time, b.time, t), (0.25, 0.25, 0.));
    }

    #[test]
    fn clip_change_retains_outgoing_playback_until_blended() {
        let mut player = AnimationPlayer {
            clip_name: "a".into(),
            time: 0.75,
            playing: false,
            speed: 0.5,
        };
        let mut transition = ClipTransition::default();
        player.play_clip(&mut transition, "b", 0.2);
        let old = transition.outgoing.as_ref().unwrap();
        assert_eq!(
            (old.clip_name.as_str(), old.time, old.playing, old.duration),
            ("a", 0.75, false, 0.2)
        );
        assert_eq!(
            (player.clip_name.as_str(), player.time, player.playing),
            ("b", 0., true)
        );
        player.play_clip(&mut transition, "c", 0.);
        assert!(transition.outgoing.is_none());
    }

    #[test]
    fn bind_pose_and_blend_preserve_local_offsets() {
        let model = crate::parsing::parse_voxel_model(include_str!(
            "../../assets/soldier_agent_female_xmas.model"
        ))
        .unwrap();
        let rest = Keyframe {
            time: 0.,
            positions: model.rest_particle_positions.clone(),
        };
        let shifted = Keyframe {
            time: 1.,
            positions: rest.positions.iter().map(|p| *p + 2. * Vec3::Y).collect(),
        };
        let mut skeleton = SkeletonData::default();
        for amount in [0., 0.5, 1.] {
            update_bones_blended(
                &mut skeleton,
                (&rest, &rest, 0.),
                (&shifted, &shifted, 0.),
                amount,
                &model,
            );
            for matrix in &skeleton.skin_matrices[..model.stick_particle_indices.len()] {
                assert!(matrix.abs_diff_eq(Mat4::from_translation(2. * amount * Vec3::Y), 1e-4));
            }
        }
    }
}
