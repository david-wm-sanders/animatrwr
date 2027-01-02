//! Compute per-view frustum decisions for diagnostics or masked skinning.
//! Visibility is independent of the order in which a view's phase is drawn.
mod gpu;
#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/visibility/fixtures.rs"
));

use super::{BillboardBuffers, BillboardDraw, VoxelBindGroups, bindings, instances, skinning};
use bevy::{
    camera::{
        primitives::{Aabb, Frustum, Sphere},
        visibility::{
            NoCpuCulling, NoFrustumCulling, RenderLayers, VisibilityRange, VisibleEntityRanges,
        },
    },
    ecs::system::lifetimeless::Read,
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderSystems,
        sync_world::RenderEntity,
    },
};
pub use gpu::VoxelVisibilityMasks;

/// Insert before adding `AnimatedPointCloudPlugin` to compare GPU masks on the
/// CPU-indirect path. This diagnostic never changes the submitted draws.
/// Inspect [`VoxelVisibilityMasks`] in the render world after preparation.
#[derive(Resource, Default)]
pub struct VoxelVisibilityProbe;

pub(super) fn register(render: &mut SubApp, masked: bool) {
    if masked {
        render.init_gpu_resource::<skinning::SkinningMask>();
    }
    render
        .init_resource::<Candidates>()
        .init_gpu_resource::<VoxelVisibilityMasks>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            gpu::prepare
                .in_set(RenderSystems::PrepareBindGroups)
                .after(instances::prepare)
                .after(bindings::prepare)
                .before(skinning::prepare),
        );
}

// World-space axes scaled by their half extents preserve rotated boxes.
// The x axis's fourth component distinguishes a box from a sphere alone.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Bounds {
    sphere: Vec4,
    axes: [Vec4; 3],
}

impl Bounds {
    pub(super) fn new(
        world: &GlobalTransform,
        aabb: Option<&Aabb>,
        sphere: Option<&Sphere>,
        skip: bool,
    ) -> Self {
        if !skip {
            if let Some(aabb) = aabb {
                let affine = world.affine();
                let extents = aabb.half_extents;
                let center = affine.transform_point3a(aabb.center);
                return Self {
                    sphere: center.extend(world.radius_vec3a(extents)),
                    axes: [
                        (affine.matrix3.x_axis * extents.x).extend(1.),
                        (affine.matrix3.y_axis * extents.y).extend(0.),
                        (affine.matrix3.z_axis * extents.z).extend(0.),
                    ],
                };
            }
            if let Some(sphere) = sphere {
                return Self {
                    sphere: sphere.center.extend(sphere.radius),
                    ..default()
                };
            }
        }
        Self {
            sphere: -Vec4::W,
            ..default()
        }
    }
}

struct Candidate {
    buffers: BillboardBuffers,
    bounds: Bounds,
    seen: bool,
}

pub(super) struct View {
    pub(super) camera: Entity,
    pub(super) pipeline: Option<bevy::render::render_resource::CachedRenderPipelineId>,
    planes: [Vec4; 5],
    pub(super) eligible: Vec<Entity>,
}

#[derive(Resource, Default)]
pub(super) struct Candidates {
    draws: bevy::ecs::entity::EntityHashMap<Candidate>,
    pub(super) views: Vec<View>,
}

impl Candidates {
    pub(super) fn iter(&self) -> impl Iterator<Item = (Entity, &BillboardBuffers)> {
        self.draws
            .iter()
            .map(|(&entity, candidate)| (entity, &candidate.buffers))
    }

    pub(super) fn buffers(&self) -> impl Iterator<Item = &BillboardBuffers> {
        self.draws.values().map(|candidate| &candidate.buffers)
    }
}

type Draw = (
    Entity,
    RenderEntity,
    Read<InheritedVisibility>,
    Option<Read<RenderLayers>>,
    Read<GlobalTransform>,
    Option<Read<Aabb>>,
    Option<Read<Sphere>>,
    Has<NoFrustumCulling>,
    Has<VisibilityRange>,
    Read<BillboardBuffers>,
);

type CameraView = (
    Entity,
    RenderEntity,
    Read<Camera>,
    Read<Frustum>,
    Option<Read<RenderLayers>>,
    Has<NoCpuCulling>,
);

// Keep offscreen candidates separate from Bevy's visible draw queue.
fn extract(
    mut candidates: ResMut<Candidates>,
    mut groups: ResMut<VoxelBindGroups>,
    cameras: Extract<Query<CameraView, With<Camera3d>>>,
    draws: Extract<Query<Draw, With<BillboardDraw>>>,
    ranges: Extract<Option<Res<VisibleEntityRanges>>>,
) {
    // Refresh the bounds and binding requests each frame. Keep the point
    // lease and pose handle while the same draw remains eligible.
    candidates.views.clear();
    for (camera, render, config, frustum, layers, skip) in &cameras {
        if !config.is_active {
            continue;
        }
        let mut view = View {
            camera: render,
            pipeline: None,
            planes: if skip {
                [Vec4::ZERO; 5]
            } else {
                core::array::from_fn(|i| frustum.half_spaces[i].normal_d())
            },
            eligible: Vec::new(),
        };
        for (main, entity, inherited, mask, world, aabb, sphere, always, ranged, buffers) in &draws
        {
            if !inherited.get()
                || !layers
                    .unwrap_or_default()
                    .intersects(mask.unwrap_or_default())
                || (ranged
                    && ranges
                        .as_ref()
                        .is_some_and(|r| !r.entity_is_in_range_of_view(main, camera)))
            {
                continue;
            }
            view.eligible.push(entity);
            let candidate = candidates.draws.entry(entity).or_insert_with(|| Candidate {
                buffers: buffers.clone(),
                bounds: Bounds::default(),
                seen: false,
            });
            if !candidate.seen {
                groups.request(buffers, true);
                if candidate.buffers != *buffers {
                    candidate.buffers.clone_from(buffers);
                }
                candidate.bounds = Bounds::new(world, aabb, sphere, always);
                candidate.seen = true;
            }
        }
        candidates.views.push(view);
    }
    candidates
        .draws
        .retain(|_, candidate| std::mem::take(&mut candidate.seen));
}
