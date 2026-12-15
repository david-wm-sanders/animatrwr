//! Clip sampling and cross-fades in particle space, followed by rigid bone transforms.
use super::LoopMode;
use super::components::{
    AnimationFinished, AnimationPlayer, AnimationSet, ClipTransition, SkeletonData, VoxelModelRef,
};
use bevy::prelude::*;
use bevy_rwr_assets::{AnimationClip, Keyframe, VoxelAnimationAsset, VoxelModelAsset};

pub(super) fn animate_skeletons(
    time: Res<Time>,
    models: Res<Assets<VoxelModelAsset>>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    loop_mode: Option<Res<LoopMode>>,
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
    let force_loop = loop_mode.as_ref().is_some_and(|mode| mode.0);
    let loop_just_enabled = force_loop && loop_mode.is_some_and(|mode| mode.is_changed());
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

        if loop_just_enabled && let Some(start) = player.finished_clip_restart_time(clip) {
            player.time = start;
            player.playing = true;
        }
        let completed = {
            let player = &mut *player;
            advance_clip(
                &mut player.time,
                &mut player.playing,
                player.speed,
                clip,
                time.delta_secs(),
                force_loop,
            )
        };
        if completed {
            finished.write(AnimationFinished {
                entity,
                clip_name: player.clip_name.clone(),
            });
        }

        let Some((frame0, frame1, fraction)) =
            sample_clip(clip, player.time, player.playing, force_loop)
        else {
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
                    force_loop,
                );
                if let Some((old0, old1, old_fraction)) =
                    sample_clip(old_clip, outgoing.time, outgoing.playing, force_loop)
                {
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

/// Evaluate a camera-planning sample without touching the live player.
pub fn sample_paused_pose(
    skeleton: &mut SkeletonData,
    model: &VoxelModelAsset,
    clip: &AnimationClip,
    time: f32,
) {
    if let Some(pose) = sample_clip(clip, time, false, false) {
        update_bones_blended(skeleton, pose, pose, 1., model);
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
    force_loop: bool,
) -> bool {
    if !*playing {
        *time = time.clamp(0.0, clip.end_time.max(0.0));
        return false;
    }
    let step = delta * speed * clip.speed;
    if (clip.looped || force_loop) && clip.end_time > 0.0 {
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
fn sample_clip(
    clip: &AnimationClip,
    time: f32,
    playing: bool,
    force_loop: bool,
) -> Option<(&Keyframe, &Keyframe, f32)> {
    let frames = &clip.keyframes;
    if frames.is_empty() {
        return None;
    }
    // Hold the authored pose when a one-shot is paused at an endpoint.
    let looping = clip.looped
        || (force_loop && clip.end_time > 0.0 && (playing || (time > 0.0 && time < clip.end_time)));
    let after = frames.partition_point(|frame| frame.time <= time);
    Some(if frames.len() == 1 {
        (&frames[0], &frames[0], 0.0)
    } else if after == 0 {
        if looping && clip.end_time > 0.0 {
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
    } else if looping && clip.end_time > frames.last()?.time {
        let last = frames.last()?;
        let first = &frames[0];
        let span = (clip.end_time - last.time + first.time).max(1e-6);
        (last, first, ((time - last.time) / span).clamp(0.0, 1.0))
    } else {
        let last = frames.last()?;
        (last, last, 0.0)
    })
}

/// Interpolate particles first, then rotate each stick along the shortest arc
/// from its bind direction to its blended direction, independent of its neighbors.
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
    let positions = &mut skeleton.particle_positions;
    positions.clear();
    positions.extend((0..model.particle_count).map(|i| {
        let old = old0.positions[i].lerp(old1.positions[i], old_fraction);
        let new = new0.positions[i].lerp(new1.positions[i], new_fraction);
        old.lerp(new, amount)
    }));
    for (bone, &(a, b)) in model.stick_particle_indices.iter().enumerate() {
        let pos_a = positions[a];
        let pos_b = positions[b];
        let rest = model.bone_rest_dirs[bone];
        let direction = (pos_b - pos_a).try_normalize().unwrap_or(rest);
        let rotation = Quat::from_rotation_arc(rest, direction);
        skeleton.bone_matrices[bone] = Mat4::from_translation(pos_a) * Mat4::from_quat(rotation);
        skeleton.skin_matrices[bone] =
            skeleton.bone_matrices[bone] * model.inverse_bind_poses[bone];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "Quarter-second steps and clamped endpoints are exact"
    )]
    fn loops_in_both_directions_and_clamps_at_completion() {
        let mut clip = AnimationClip {
            looped: true,
            end_time: 1.,
            speed: 2.,
            keyframes: vec![],
        };
        let (mut time, mut playing) = (0.75, true);
        assert!(!advance_clip(
            &mut time,
            &mut playing,
            0.5,
            &clip,
            0.5,
            false
        ));
        assert_eq!(time, 0.25);
        assert!(!advance_clip(
            &mut time,
            &mut playing,
            -1.,
            &clip,
            0.25,
            false
        ));
        assert_eq!(time, 0.75);
        clip.looped = false;
        assert!(advance_clip(
            &mut time,
            &mut playing,
            -1.,
            &clip,
            0.5,
            false
        ));
        assert_eq!((time, playing), (0., false));
        assert!(!advance_clip(
            &mut time,
            &mut playing,
            1.,
            &clip,
            0.5,
            false
        ));
        assert_eq!(time, 0.);
    }

    #[test]
    fn loop_mode_wraps_one_shots_in_both_directions_and_leaves_zero_duration_clips_alone() {
        let mut clip = AnimationClip {
            looped: false,
            end_time: 1.,
            speed: 1.,
            keyframes: vec![],
        };
        let (mut time, mut playing) = (0.75, true);
        assert!(!advance_clip(&mut time, &mut playing, 1., &clip, 0.5, true));
        assert_eq!((time, playing), (0.25, true));
        assert!(!advance_clip(
            &mut time,
            &mut playing,
            -1.,
            &clip,
            0.5,
            true
        ));
        assert_eq!((time, playing), (0.75, true));
        assert!(advance_clip(&mut time, &mut playing, 1., &clip, 0.5, false));
        assert_eq!((time, playing), (1., false));
        assert!(!advance_clip(&mut time, &mut playing, 1., &clip, 0.5, true));
        assert_eq!((time, playing), (1., false));

        clip.end_time = 0.;
        (time, playing) = (0., true);
        assert!(!advance_clip(&mut time, &mut playing, 1., &clip, 0.5, true));
        assert_eq!((time, playing), (0.5, true));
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
        let (a, b, t) = sample_clip(&clip, 0., true, false).unwrap();
        assert_eq!((a.time, b.time, t), (0.75, 0.25, 0.5));
        clip.keyframes.pop();
        let (a, b, t) = sample_clip(&clip, 0.9, true, false).unwrap();
        assert_eq!((a.time, b.time, t), (0.25, 0.25, 0.));
    }

    #[test]
    fn loop_mode_blends_across_the_seam_but_holds_paused_endpoints() {
        let clip = AnimationClip {
            looped: false,
            end_time: 1.,
            speed: 1.,
            keyframes: [0.25, 0.75]
                .map(|time| Keyframe {
                    time,
                    positions: vec![],
                })
                .into(),
        };
        let (a, b, t) = sample_clip(&clip, 0., true, true).unwrap();
        assert_eq!((a.time, b.time, t), (0.75, 0.25, 0.5));
        let (a, b, t) = sample_clip(&clip, 0., false, true).unwrap();
        assert_eq!((a.time, b.time, t), (0.25, 0.25, 0.));
        let (a, b, t) = sample_clip(&clip, 1., false, true).unwrap();
        assert_eq!((a.time, b.time, t), (0.75, 0.75, 0.));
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
    fn moving_a_neighbor_does_not_twist_the_shortest_arc() {
        let model = bevy_rwr_assets::parse_voxel_model(
            r#"<model>
                <voxels><voxel x="1" y="1" z="0" r="1" g="1" b="1"/></voxels>
                <skeletonVoxelBindings>
                    <group constraintIndex="0"><voxel index="0"/></group>
                </skeletonVoxelBindings>
                <skeleton>
                    <particle id="0" x="1" y="0" z="0"/>
                    <particle id="1" x="2" y="0" z="0"/>
                    <particle id="2" x="2" y="1" z="0"/>
                    <stick a="0" b="1"/>
                    <stick a="1" b="2"/>
                </skeleton>
            </model>"#,
        )
        .unwrap();
        let mut skeleton = SkeletonData::default();
        let pivot = Vec3::new(3., 4., 5.);
        let tip = pivot + Vec3::Y;
        for neighbor in [Vec3::NEG_X, Vec3::Z] {
            let frame = Keyframe {
                time: 0.,
                positions: vec![pivot, tip, tip + neighbor],
            };
            let pose = (&frame, &frame, 0.);
            update_bones_blended(&mut skeleton, pose, pose, 1., &model);

            assert_eq!(skeleton.particle_positions[..2], [pivot, tip]);
            let skin = skeleton.skin_matrices[0];
            let origin = skin.transform_point3(model.rest_particle_positions[0]);
            assert!(origin.abs_diff_eq(pivot, 1e-5));
            // The quarter turn from +X to +Y carries the voxel's +Y offset to -X.
            let voxel = skin.transform_point3(model.points[0].position);
            assert!(voxel.abs_diff_eq(pivot - Vec3::X, 1e-5));
        }
    }

    #[test]
    fn bind_pose_and_blend_preserve_local_offsets() {
        let model =
            bevy_rwr_assets::parse_voxel_model(include_str!("../examples/assets/arm.model"))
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
            assert_eq!(skeleton.particle_positions.len(), rest.positions.len());
            for (&position, &origin) in skeleton.particle_positions.iter().zip(&rest.positions) {
                assert!(position.abs_diff_eq(origin + 2. * amount * Vec3::Y, 1e-5));
            }
            for matrix in &skeleton.skin_matrices[..model.stick_particle_indices.len()] {
                assert!(matrix.abs_diff_eq(Mat4::from_translation(2. * amount * Vec3::Y), 1e-4));
            }
        }
    }
}
