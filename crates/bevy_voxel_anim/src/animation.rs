//! Clip sampling and cross-fades in particle space, followed by rigid bone transforms.
use super::components::{
    AnimationFinished, AnimationPlayer, AnimationSet, ClipTransition, SkeletonData, VoxelModelRef,
};
use super::{
    LoopMode, PoseEvaluationPolicy, PoseSampler, RotationSettings,
    rotation::{Sample, Stick},
};
use bevy::prelude::*;
use bevy_rwr_assets::{AnimationClip, Keyframe, VoxelAnimationAsset, VoxelModelAsset};

pub(super) mod culling;
#[cfg(test)]
mod deferred;
#[cfg(test)]
pub(crate) mod parallel;
#[cfg(test)]
mod paused;
#[cfg(test)]
pub(crate) mod profile;
#[cfg(any(test, all(feature = "parallel-playback", not(target_arch = "wasm32"))))]
pub(crate) mod workers;

type Actor = (
    Entity,
    &'static mut SkeletonData,
    &'static mut AnimationPlayer,
    Ref<'static, AnimationSet>,
    Ref<'static, VoxelModelRef>,
    &'static mut ClipTransition,
);

// Only the need to catch up persists. A camera exclusion is evidence for
// one update, never a licence to reuse last frame's visibility.
#[derive(Component, Default)]
pub(super) struct PoseState {
    pending: bool,
    outside_distance: Option<f32>,
}

impl PoseState {
    #[cfg(test)]
    pub(crate) fn pending(&self) -> bool {
        self.pending
    }

    fn can_defer(&self, policy: PoseEvaluationPolicy) -> bool {
        let Some(distance) = self.outside_distance else {
            return false;
        };
        if !distance.is_finite() || distance < 0. {
            return false;
        }
        match policy {
            PoseEvaluationPolicy::Always => false,
            PoseEvaluationPolicy::WhenVisible => true,
            PoseEvaluationPolicy::WhenVisibleOrNearby { radius } => {
                radius >= 0. && distance > radius
            }
        }
    }
}

type PlaybackActor = (
    Actor,
    Option<Ref<'static, PoseEvaluationPolicy>>,
    &'static mut PoseState,
);

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Playback<'w> {
    time: Res<'w, Time>,
    models: Res<'w, Assets<VoxelModelAsset>>,
    animations: Res<'w, Assets<VoxelAnimationAsset>>,
    loop_mode: Option<Res<'w, LoopMode>>,
    rotation: Option<Res<'w, RotationSettings>>,
}

pub(super) fn animate_skeletons(
    playback: Playback,
    mut sampler: Local<PoseSampler>,
    mut previous_loop: Local<bool>,
    mut finished: MessageWriter<AnimationFinished>,
    mut query: Query<PlaybackActor>,
) {
    #[cfg(test)]
    let _timer = profile::PLAYBACK.start();
    let settings = playback.settings();
    let refresh = playback.refresh_required(sampler.settings, &mut previous_loop);
    sampler.configure(settings);
    for actor in &mut query {
        if let Some(message) = playback.step(&mut sampler, actor, refresh) {
            finished.write(message);
        }
    }
}

impl Playback<'_> {
    // Asset events arrive after Update. Conservatively refresh all paused
    // actors on collection writes (including event drains) so same-handle
    // edits take effect immediately, even in worlds without asset events.
    fn refresh_required(&self, previous: RotationSettings, previous_loop: &mut bool) -> bool {
        let changed = *previous_loop != self.force_loop();
        *previous_loop = self.force_loop();
        self.models.is_changed()
            || self.animations.is_changed()
            || previous != self.settings()
            || changed
            || self.loop_just_enabled()
    }

    fn step(
        &self,
        sampler: &mut PoseSampler,
        (actor, policy, mut state): bevy::ecs::query::QueryItem<'_, '_, PlaybackActor>,
        refresh: bool,
    ) -> Option<AnimationFinished> {
        let defer = policy.is_some_and(|policy| !policy.is_changed() && state.can_defer(*policy))
            && !actor.1.particle_positions.is_empty();
        if state.outside_distance.is_some() {
            state.outside_distance = None;
        }
        if !refresh && (!state.pending || defer) && unchanged_pause(&actor) {
            #[cfg(test)]
            profile::REUSED.record();
            return None;
        }
        #[cfg(test)]
        {
            if actor.2.playing || actor.5.outgoing.is_some() {
                profile::ADVANCED.record();
            }
            if defer {
                profile::DEFERRED.record();
            }
        }
        let (message, updated) = self.evaluate((!defer).then_some(sampler), actor);
        let pending = !updated;
        if state.pending != pending {
            state.pending = pending;
        }
        message
    }
}

// Check before mutating the clock or transition. A paused incoming clip can
// still have a moving outgoing pose, and a seek can leave playing false.
fn unchanged_pause(
    (_, skeleton, player, set, model, transition): &bevy::ecs::query::QueryItem<'_, '_, Actor>,
) -> bool {
    !player.playing
        && !player.is_changed()
        && transition.outgoing.is_none()
        && !transition.is_changed()
        && !set.is_changed()
        && !model.is_changed()
        && !skeleton.is_changed()
        && !skeleton.particle_positions.is_empty()
}

impl Playback<'_> {
    fn settings(&self) -> RotationSettings {
        self.rotation.as_deref().copied().unwrap_or_default()
    }

    fn force_loop(&self) -> bool {
        self.loop_mode.as_ref().is_some_and(|mode| mode.0)
    }

    fn loop_just_enabled(&self) -> bool {
        self.loop_mode
            .as_ref()
            .is_some_and(|mode| mode.0 && mode.is_changed())
    }

    // An absent sampler advances only the logical state. Completion belongs
    // to the clock, even when the terminal pose will be sampled later.
    fn evaluate(
        &self,
        sampler: Option<&mut PoseSampler>,
        (entity, mut skeleton, mut player, animation_set, model_ref, mut transition): bevy::ecs::query::QueryItem<'_, '_, Actor>,
    ) -> (Option<AnimationFinished>, bool) {
        let (Some(animation), Some(model)) = (
            self.animations.get(&animation_set.0),
            self.models.get(&model_ref.0),
        ) else {
            return (None, false);
        };
        let Some(&clip_idx) = animation.name_to_index.get(&player.clip_name) else {
            return (None, false);
        };
        let clip = &animation.clips[clip_idx];
        if clip.keyframes.is_empty() {
            return (None, false);
        }
        let force_loop = self.force_loop();
        if self.loop_just_enabled()
            && let Some(start) = player.finished_clip_restart_time(clip)
        {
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
                self.time.delta_secs(),
                force_loop,
            )
        };
        let message = completed.then(|| AnimationFinished {
            entity,
            clip_name: player.clip_name.clone(),
        });

        let outgoing = advance_transition(
            &mut transition,
            animation,
            self.time.delta_secs(),
            force_loop,
        );
        let Some(sampler) = sampler else {
            return (message, false);
        };
        let Some(pose) = sample(clip, player.time, player.playing, force_loop) else {
            return (message, false);
        };
        let (old, amount) = outgoing
            .and_then(|(clip, time, playing, amount)| {
                sample(clip, time, playing, force_loop).map(|old| (old, amount))
            })
            .unwrap_or((pose, 1.));
        let updated = sampler.update_bones_blended(&mut skeleton, old, pose, amount, model);
        (message, updated)
    }
}

// Keep the final blend sample available for this frame even after retiring
// the outgoing clock. No particle lookup is needed to advance the blend.
fn advance_transition<'a>(
    transition: &mut ClipTransition,
    animation: &'a VoxelAnimationAsset,
    delta: f32,
    force_loop: bool,
) -> Option<(&'a AnimationClip, f32, bool, f32)> {
    let outgoing = transition.outgoing.as_mut()?;
    let Some(clip) = animation
        .name_to_index
        .get(&outgoing.clip_name)
        .map(|&index| &animation.clips[index])
        .filter(|clip| !clip.keyframes.is_empty())
    else {
        transition.outgoing = None;
        return None;
    };
    outgoing.elapsed += delta;
    advance_clip(
        &mut outgoing.time,
        &mut outgoing.playing,
        outgoing.speed,
        clip,
        delta,
        force_loop,
    );
    let amount = (outgoing.elapsed / outgoing.duration).clamp(0., 1.);
    let blend = (clip, outgoing.time, outgoing.playing, amount);
    if amount >= 1. {
        transition.outgoing = None;
    }
    Some(blend)
}

/// Evaluate a pose with the default local transport range. Use [`PoseSampler`] for configurable rotation.
pub fn sample_paused_pose(
    skeleton: &mut SkeletonData,
    model: &VoxelModelAsset,
    clip: &AnimationClip,
    time: f32,
) {
    PoseSampler::default().sample_paused_pose(skeleton, model, clip, time);
}

impl PoseSampler {
    /// Evaluate a camera-planning sample without advancing a player.
    pub fn sample_paused_pose(
        &mut self,
        skeleton: &mut SkeletonData,
        model: &VoxelModelAsset,
        clip: &AnimationClip,
        time: f32,
    ) {
        if let Some(pose) = sample(clip, time, false, false) {
            self.update_bones_blended(skeleton, pose, pose, 1., model);
        }
    }
}

pub(super) fn sample(
    clip: &AnimationClip,
    time: f32,
    playing: bool,
    force_loop: bool,
) -> Option<Sample<'_>> {
    let looping = clip.looped
        || (force_loop && clip.end_time > 0.0 && (playing || (time > 0.0 && time < clip.end_time)));
    Some(Sample {
        clip,
        time,
        looping,
        frames: surrounding_frames(clip, time, looping)?,
    })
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

fn surrounding_frames(
    clip: &AnimationClip,
    time: f32,
    looping: bool,
) -> Option<(&Keyframe, &Keyframe, f32)> {
    let frames = &clip.keyframes;
    frames.first()?;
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

impl PoseSampler {
    pub(super) fn update_bones_blended(
        &mut self,
        skeleton: &mut SkeletonData,
        outgoing: Sample<'_>,
        incoming: Sample<'_>,
        amount: f32,
        model: &VoxelModelAsset,
    ) -> bool {
        let (old0, old1, _) = outgoing.frames;
        let (new0, new1, _) = incoming.frames;
        if old0.positions.len() != model.particle_count
            || old1.positions.len() != model.particle_count
            || new0.positions.len() != model.particle_count
            || new1.positions.len() != model.particle_count
        {
            error_once!("Animation frame positions do not match the model particle count");
            return false;
        }
        let positions = &mut skeleton.particle_positions;
        positions.clear();
        positions.extend(
            (0..model.particle_count)
                .map(|i| outgoing.position(i).lerp(incoming.position(i), amount)),
        );
        #[cfg(test)]
        let _bones = profile::BONES.detail();
        for (bone, &(a, b)) in model.stick_particle_indices.iter().enumerate() {
            let pos_a = positions[a];
            let pos_b = positions[b];
            let rest = model.bone_rest_dirs[bone];
            let direction = (pos_b - pos_a).try_normalize().unwrap_or(rest);
            let rotation =
                self.rotation(Stick { rest, a, b }, direction, outgoing, incoming, amount);
            skeleton.bone_matrices[bone] =
                Mat4::from_translation(pos_a) * Mat4::from_quat(rotation);
            skeleton.skin_matrices[bone] =
                skeleton.bone_matrices[bone] * model.inverse_bind_poses[bone];
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(frame: Keyframe) -> AnimationClip {
        AnimationClip {
            looped: false,
            end_time: 0.,
            speed: 1.,
            keyframes: vec![frame],
        }
    }

    #[test]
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
        let (a, b, t) = sample(&clip, 0., true, false).unwrap().frames;
        assert_eq!((a.time, b.time, t), (0.75, 0.25, 0.5));
        clip.keyframes.pop();
        let (a, b, t) = sample(&clip, 0.9, true, false).unwrap().frames;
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
        let (a, b, t) = sample(&clip, 0., true, true).unwrap().frames;
        assert_eq!((a.time, b.time, t), (0.75, 0.25, 0.5));
        let (a, b, t) = sample(&clip, 0., false, true).unwrap().frames;
        assert_eq!((a.time, b.time, t), (0.25, 0.25, 0.));
        let (a, b, t) = sample(&clip, 1., false, true).unwrap().frames;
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

    fn elbow() -> VoxelModelAsset {
        bevy_rwr_assets::parse_voxel_model(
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
        .unwrap()
    }

    fn reversal() -> AnimationClip {
        let back = Vec3::new(-1., 0.02, 0.02);
        AnimationClip {
            end_time: 1.,
            speed: 1.,
            looped: true,
            keyframes: [back, Vec3::Y, Vec3::NEG_X, Vec3::Z, back]
                .into_iter()
                .zip([0.05, 0.25, 0.5, 0.75, 0.95])
                .map(|(tip, time)| Keyframe {
                    time,
                    positions: vec![Vec3::ZERO, tip, tip + Vec3::Y],
                })
                .collect(),
        }
    }

    fn sample_arm(
        sampler: &mut PoseSampler,
        clip: &AnimationClip,
        model: &VoxelModelAsset,
        t: f32,
    ) -> Mat4 {
        let mut pose = SkeletonData::default();
        sampler.sample_paused_pose(&mut pose, model, clip, t);
        let bone = pose.bone_matrices[0];
        let corners = crate::BoneBounds::new(&model.points)
            .world_corners(&pose.skin_matrices, &GlobalTransform::IDENTITY)
            .unwrap();
        // This fixture has one off-axis voxel, so every corner is the posed voxel.
        let point = pose.skin_matrices[0].transform_point3(model.points[0].position.as_vec3());
        assert!(corners.iter().all(|p| p.abs_diff_eq(point, 1e-5)));
        assert!(bone.is_finite());
        assert!(
            bone.transform_vector3(Vec3::X)
                .abs_diff_eq(pose.particle_positions[1].normalize(), 0.001)
        );
        bone
    }

    #[test]
    fn rotations_are_seekable_in_both_directions_across_reversals_and_loop_seam() {
        use crate::RotationMethod::{CorrectedSlerp, LocalTransport, ShortestArc};
        let model = elbow();
        let clip = reversal();
        let mut sampler = PoseSampler::default();
        let baseline = sample_arm(&mut sampler, &clip, &model, 0.5);
        for method in [ShortestArc, CorrectedSlerp, LocalTransport] {
            sampler.configure(RotationSettings {
                method,
                ..default()
            });
            let times = [0., 0.05, 0.1, 0.25, 0.45, 0.49, 0.5, 0.51, 0.55, 0.95, 1.];
            let poses = times.map(|t| sample_arm(&mut sampler, &clip, &model, t));
            assert!(poses[0].abs_diff_eq(poses[10], 1e-5));
            for (t, pose) in times.into_iter().zip(poses).rev() {
                assert_eq!(sample_arm(&mut sampler, &clip, &model, t), pose);
            }
        }
        assert_eq!(sample_arm(&mut sampler, &clip, &model, 0.5), baseline);
    }

    #[test]
    fn local_transport_rebuilds_for_changed_keys_even_when_the_current_stick_did_not_move() {
        let model = elbow();
        let mut clip = reversal();
        clip.looped = false;
        let settings = RotationSettings {
            method: crate::RotationMethod::LocalTransport,
            ..default()
        };
        let mut sampler = PoseSampler::new(settings);
        let before = sample_arm(&mut sampler, &clip, &model, 0.5);
        clip.keyframes[1].positions[1] = Vec3::Z;
        let after = sample_arm(&mut sampler, &clip, &model, 0.5);
        assert!(!before.abs_diff_eq(after, 1e-3));
        assert_eq!(
            after,
            sample_arm(&mut PoseSampler::new(settings), &clip, &model, 0.5)
        );
    }

    #[test]
    fn moving_cross_fades_keep_the_same_particles_and_align_the_bone() {
        use crate::RotationMethod::{CorrectedSlerp, LocalTransport, ShortestArc};
        let model = elbow();
        let clip = reversal();
        let mut other = reversal();
        for key in &mut other.keyframes {
            for p in &mut key.positions {
                *p += Vec3::Y;
            }
        }
        for method in [ShortestArc, LocalTransport, CorrectedSlerp] {
            let mut sampler = PoseSampler::new(RotationSettings {
                method,
                ..default()
            });
            let mut pose = SkeletonData::default();
            for amount in [0., 0.25, 0.5, 0.75, 1.] {
                let old = sample(&clip, 0.42 + 0.08 * amount, true, false).unwrap();
                let new = sample(&other, 0.5 + 0.08 * amount, true, false).unwrap();
                sampler.update_bones_blended(&mut pose, old, new, amount, &model);
                let bone = pose.bone_matrices[0];
                let start = Vec3::Y * amount;
                let tip = old.position(1).lerp(new.position(1), amount);
                assert!(bone.transform_point3(Vec3::ZERO).abs_diff_eq(start, 1e-5));
                assert!(
                    bone.transform_vector3(Vec3::X)
                        .abs_diff_eq((tip - start).normalize(), 0.001)
                );
            }
        }
    }

    #[test]
    fn moving_a_neighbor_does_not_twist_the_shortest_arc() {
        let model = elbow();
        let mut skeleton = SkeletonData::default();
        let pivot = Vec3::new(3., 4., 5.);
        let tip = pivot + Vec3::Y;
        for neighbor in [Vec3::NEG_X, Vec3::Z] {
            let frame = Keyframe {
                time: 0.,
                positions: vec![pivot, tip, tip + neighbor],
            };
            sample_paused_pose(&mut skeleton, &model, &single(frame), 0.);

            assert_eq!(skeleton.particle_positions[..2], [pivot, tip]);
            let skin = skeleton.skin_matrices[0];
            let origin = skin.transform_point3(model.rest_particle_positions[0]);
            assert!(origin.abs_diff_eq(pivot, 1e-5));
            // The quarter turn from +X to +Y carries the voxel's +Y offset to -X.
            let voxel = skin.transform_point3(model.points[0].position.as_vec3());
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
        let rest = single(rest);
        let shifted = single(shifted);
        for amount in [0., 0.5, 1.] {
            PoseSampler::default().update_bones_blended(
                &mut skeleton,
                sample(&rest, 0., false, false).unwrap(),
                sample(&shifted, 0., false, false).unwrap(),
                amount,
                &model,
            );
            assert_eq!(
                skeleton.particle_positions.len(),
                rest.keyframes[0].positions.len()
            );
            for (&position, &origin) in skeleton
                .particle_positions
                .iter()
                .zip(&rest.keyframes[0].positions)
            {
                assert!(position.abs_diff_eq(origin + 2. * amount * Vec3::Y, 1e-5));
            }
            for matrix in &skeleton.skin_matrices[..model.stick_particle_indices.len()] {
                assert!(matrix.abs_diff_eq(Mat4::from_translation(2. * amount * Vec3::Y), 1e-4));
            }
        }
    }
}
