//! Clip sampling and cross-fades in particle space, followed by rigid bone transforms.
use bevy::prelude::*;
use crate::assets::*;
use crate::components::*;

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
        let blend = if let Some(outgoing) = transition.outgoing.as_mut() {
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
            1.0
        } else {
            1.0
        };
        if blend >= 1.0 {
            update_bones_blended(
                &mut skeleton,
                (frame0, frame1, fraction),
                (frame0, frame1, fraction),
                1.0,
                model,
            );
        }
    }
}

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
        let animated_axis = animated_reference
            .map(|axis| project_axis(axis, direction))
            .filter(|axis| axis.length_squared() > 1e-6)
            .unwrap_or_else(|| {
                // Isolated/degenerate sticks keep a deterministic frame, including
                // when the animated direction is exactly opposite the rest axis.
                let fallback = if rest.dot(direction) < -0.9999 {
                    rest_axis
                } else {
                    Quat::from_rotation_arc(rest, direction) * rest_axis
                };
                let projected = project_axis(fallback, direction);
                if projected.length_squared() > 1e-6 {
                    projected
                } else {
                    stable_perpendicular(direction)
                }
            });
        let rotation = rotation_between_frames(rest, rest_axis, direction, animated_axis);
        skeleton.bone_matrices[bone] = Mat4::from_translation(pos_a) * Mat4::from_quat(rotation);
        skeleton.skin_matrices[bone] =
            skeleton.bone_matrices[bone] * model.inverse_bind_poses[bone];
    }
}

fn project_axis(axis: Vec3, direction: Vec3) -> Vec3 {
    (axis - direction * axis.dot(direction))
        .try_normalize()
        .unwrap_or(Vec3::ZERO)
}

fn stable_perpendicular(direction: Vec3) -> Vec3 {
    let reference =
        if direction.x.abs() <= direction.y.abs() && direction.x.abs() <= direction.z.abs() {
            Vec3::X
        } else if direction.y.abs() <= direction.z.abs() {
            Vec3::Y
        } else {
            Vec3::Z
        };
    project_axis(reference, direction)
}

fn rotation_between_frames(
    rest_direction: Vec3,
    rest_axis: Vec3,
    animated_direction: Vec3,
    animated_axis: Vec3,
) -> Quat {
    let rest_y = project_axis(rest_axis, rest_direction);
    let rest_z = rest_direction.cross(rest_y).normalize();
    let animated_y = project_axis(animated_axis, animated_direction);
    let animated_z = animated_direction.cross(animated_y).normalize();
    let rest_frame = Mat3::from_cols(rest_direction, rest_y, rest_z);
    let animated_frame = Mat3::from_cols(animated_direction, animated_y, animated_z);
    Quat::from_mat3(&(animated_frame * rest_frame.transpose()))
}
