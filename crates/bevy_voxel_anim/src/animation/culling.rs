//! Conservative early rejection for opt-in rendered characters. The normal
//! post-propagation AABBs still decide which draws reach each view.
#[cfg(test)]
mod tests;
mod views;

use super::{Playback, PoseState};
use crate::{
    BoneBounds, PoseEvaluationPolicy, SkinnedUniforms, VoxelGeometryCache, VoxelOutlineSettings,
    bounds::CachedCenters,
    components::{AnimationPlayer, AnimationSet, ClipTransition, SkinnedBillboard, VoxelModelRef},
};
use bevy::{
    camera::visibility::{NoFrustumCulling, RenderLayers},
    math::Vec3A,
    prelude::*,
};
use bevy_rwr_assets::{AnimationClip, MAX_BONES, VoxelAnimationAsset, VoxelModelAsset};
use std::collections::HashMap;
use views::Cameras;

type Key = (
    AssetId<VoxelModelAsset>,
    AssetId<VoxelAnimationAsset>,
    usize,
);

// Name and index aliases share a key. Tracked collection writes invalidate the
// whole cache before lookup, including edits that keep the same asset ID.
#[derive(Resource, Default)]
pub(crate) struct ClipBounds {
    radii: HashMap<Key, Option<f32>>,
    #[cfg(test)]
    stats: Stats,
    #[cfg(test)]
    margins: Option<[f32; 2]>,
}

#[cfg(test)]
#[derive(Default)]
struct Stats {
    builds: usize,
    hits: usize,
    time: std::time::Duration,
}

impl ClipBounds {
    fn radius(&mut self, key: Key, model: &VoxelModelAsset, clip: &AnimationClip) -> Option<f32> {
        if let Some(&radius) = self.radii.get(&key) {
            #[cfg(test)]
            {
                self.stats.hits += 1;
            }
            return radius;
        }
        #[cfg(test)]
        let _miss = super::profile::MISSES.start();
        #[cfg(test)]
        let start = std::time::Instant::now();
        let radius = clip_radius(model, clip);
        self.radii.insert(key, radius);
        #[cfg(test)]
        {
            self.stats.builds += 1;
            self.stats.time += start.elapsed();
        }
        radius
    }
}

// The pivot interpolates inside the convex hull of its keys. Rotation
// preserves the point's distance from that pivot, even between keyframes.
fn clip_radius(model: &VoxelModelAsset, clip: &AnimationClip) -> Option<f32> {
    let center = model.rest_pose_center;
    if !center.is_finite() || model.points.is_empty() || clip.keyframes.is_empty() {
        return None;
    }
    let mut offsets = [-1_f32; MAX_BONES];
    let mut radius = 0_f32;
    for point in &model.points {
        let pos = point.position.as_vec3();
        let i = point.bone_index as usize;
        let offset = model
            .inverse_bind_poses
            .get(i)?
            .transform_point3(pos)
            .length();
        if !offset.is_finite() {
            return None;
        }
        offsets[i] = offsets[i].max(offset);
        radius = radius.max(pos.distance(center));
    }
    for (i, offset) in offsets.into_iter().enumerate().filter(|(_, d)| *d >= 0.) {
        let &(pivot, _) = model.stick_particle_indices.get(i)?;
        for key in &clip.keyframes {
            if key.positions.len() != model.particle_count {
                return None;
            }
            let reach = center.distance(*key.positions.get(pivot)?) + offset;
            if !reach.is_finite() {
                return None;
            }
            radius = radius.max(reach);
        }
    }
    Some(radius)
}

type Character<'a> = (
    Entity,
    &'a PoseEvaluationPolicy,
    &'a mut PoseState,
    &'a Transform,
    &'a Children,
    &'a BoneBounds,
    &'a CachedCenters,
    &'a VoxelModelRef,
    &'a AnimationSet,
    &'a AnimationPlayer,
    &'a ClipTransition,
);

type Draw<'a> = (
    &'a SkinnedBillboard,
    &'a Transform,
    &'a SkinnedUniforms,
    Option<&'a RenderLayers>,
    Has<NoFrustumCulling>,
);

// Only direct, unparented roots and their single render child participate.
// GlobalTransform and ViewVisibility can both describe the previous frame.
pub(crate) fn select(
    playback: Playback,
    geometry: Res<VoxelGeometryCache>,
    mut cache: ResMut<ClipBounds>,
    outlines: Option<Res<VoxelOutlineSettings>>,
    cameras: Cameras,
    mut actors: Query<Character, Without<ChildOf>>,
    draws: Query<Draw>,
) {
    #[cfg(test)]
    let _timer = super::profile::SELECT.start();
    if playback.models.is_changed() || playback.animations.is_changed() {
        cache.radii.clear();
        return;
    }
    if actors.is_empty() {
        return;
    }
    let outlines = outlines.as_deref().copied().unwrap_or_default();
    // Re-enter at 5% beyond the viewport. Only leave again at 10% so
    // small camera reversals at the fringe do not keep switching poses.
    let margins = [0.05, 0.10];
    #[cfg(test)]
    let margins = cache.margins.unwrap_or(margins);
    let views = cameras.current(margins);
    if views.is_empty() {
        return;
    }
    for (
        entity,
        policy,
        mut state,
        root,
        children,
        bounds,
        previous,
        rig,
        set,
        player,
        transition,
    ) in &mut actors
    {
        if *policy == PoseEvaluationPolicy::Always || children.len() != 1 {
            continue;
        }
        let Ok((billboard, child, appearance, layers, false)) = draws.get(children[0]) else {
            continue;
        };
        if billboard.skeleton != entity
            || billboard.model != rig.0
            || !geometry.matches(rig.0.id(), bounds)
        {
            continue;
        }
        let (Some(model), Some(library)) =
            (playback.models.get(&rig.0), playback.animations.get(&set.0))
        else {
            continue;
        };
        let mut radius_for = |name: &str| {
            let &index = library.name_to_index.get(name)?;
            cache.radius(
                (rig.0.id(), set.0.id(), index),
                model,
                library.clips.get(index)?,
            )
        };
        let Some(mut radius) = radius_for(&player.clip_name) else {
            continue;
        };
        if let Some(outgoing) = &transition.outgoing {
            let Some(old) = radius_for(&outgoing.clip_name) else {
                continue;
            };
            radius = radius.max(old);
        }

        // The last uploaded pose might belong to a different clip. It must
        // also be outside before leaving its row unchanged.
        let center = model.rest_pose_center;
        let stale = (previous.0.center - Vec3A::from(center)).abs() + previous.0.half_extents;
        let world = root.compute_affine() * child.compute_affine();
        let Ok(size) = outlines.apply(*appearance).dimensions() else {
            continue;
        };
        let Some(sphere) =
            views::Sphere::new(world, center, radius, stale.length(), size.max_width())
        else {
            continue;
        };
        if let Some(distance) =
            views::outside(&views, layers.unwrap_or_default(), sphere, state.pending)
        {
            state.outside_distance = Some(distance);
        }
    }
}
