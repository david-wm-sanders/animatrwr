//! Publish typed assets before visibility. The adapter still owns its 17-matrix children.
use super::{BillboardDraw, GpuCloudInstance, registry::Registry};
use bevy::{
    camera::visibility::VisibilitySystems,
    ecs::entity::{EntityHashMap, EntityHashSet},
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems,
        render_asset::{RenderAssets, prepare_assets},
        renderer::RenderQueue,
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_world::RenderEntity,
    },
};
use bevy_animated_pointclouds::{
    CloudPages, CloudPose, CloudSet, PointCloud, PointCloud3d, SkinnedUniforms, SkinnedVoxels,
    VoxelPoint8,
    pool::{Lease, PageUploads},
    poses::{PoseSlot, PoseTable},
};

pub(super) type Extended = SkinnedVoxels<32>;

pub(super) fn install(app: &mut App, registry: &Registry) {
    if registry.get::<Extended>().is_some() {
        app.add_systems(
            PostUpdate,
            publish::<Extended>
                .after(CloudSet::Stage)
                .before(VisibilitySystems::CheckVisibility),
        );
        app.sub_app_mut(RenderApp)
            .init_gpu_resource::<ExtendedDraws>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Render,
                upload
                    .in_set(RenderSystems::QueueMeshes)
                    .after(prepare_assets::<GpuShaderBuffer>),
            );
    }
}

#[derive(Component)]
pub(super) struct Published<L: bevy_animated_pointclouds::CloudLayout>(pub(super) Lease<L::Point>);

type Handles<'a, L> = (
    Entity,
    &'a PointCloud3d<L>,
    Option<&'a Published<L>>,
    Option<&'a SkinnedUniforms>,
);
type Detached<L> = (With<Published<L>>, Without<PointCloud3d<L>>);
fn publish<L: bevy_animated_pointclouds::CloudLayout + bevy::reflect::TypePath>(
    mut commands: Commands,
    assets: Res<Assets<PointCloud<L>>>,
    pages: Res<CloudPages<L>>,
    handles: Query<Handles<L>>,
    removed: Query<Entity, Detached<L>>,
) {
    for entity in &removed {
        commands
            .entity(entity)
            .remove::<(Published<L>, BillboardDraw)>();
    }
    for (entity, handle, previous, style) in &handles {
        let Some(lease) = pages.current(handle, &assets) else {
            if previous.is_some() {
                commands
                    .entity(entity)
                    .remove::<(Published<L>, BillboardDraw)>();
            }
            continue;
        };
        if previous.is_some_and(|p| p.0 == *lease) {
            continue;
        }
        let mut draw = commands.entity(entity);
        if style.is_none() {
            draw.insert(SkinnedUniforms::default());
        }
        draw.insert((
            Published::<L>(lease.clone()),
            BillboardDraw {
                point_count: lease.point_count(),
            },
        ));
    }
}

#[cfg(feature = "static-cloud")]
pub(super) fn install_static(app: &mut App) {
    app.add_systems(
        PostUpdate,
        publish::<bevy_animated_pointclouds::StaticCloud>
            .after(CloudSet::Lease)
            .before(VisibilitySystems::CheckVisibility),
    );
}

// Keep a separate revision cursor for each point pool. A 32-matrix page must
// never reach the 17-matrix billboard fallback, even if their slot numbers agree.
#[derive(Resource, Default)]
pub(super) struct ExtendedDraws {
    pub uploads: PageUploads<VoxelPoint8>,
    pub members: EntityHashSet,
    pub ready: EntityHashMap<ExtendedDraw>,
}
pub(super) struct ExtendedDraw {
    pub points: Lease<VoxelPoint8>,
    pub poses: Handle<ShaderBuffer>,
    pub row: GpuCloudInstance,
    pub slot: u16,
    pub active: usize,
}
type Source = (
    RenderEntity,
    &'static Published<Extended>,
    &'static GlobalTransform,
    &'static ViewVisibility,
    Option<&'static SkinnedUniforms>,
    Option<&'static CloudPose<32>>,
    Option<&'static PoseSlot<32>>,
);
fn extract(
    sources: Extract<Query<Source>>,
    pages: Extract<Res<CloudPages<Extended>>>,
    poses: Extract<Res<PoseTable<32>>>,
    mut draws: ResMut<ExtendedDraws>,
) {
    draws.uploads.collect(&pages.pool);
    draws.members.clear();
    draws.ready.clear();
    for (entity, published, world, visible, style, pose, slot) in &sources {
        if !visible.get() {
            continue;
        }
        draws.members.insert(entity);
        let (Some(style), Some(pose), Some(slot), Some(page)) = (style, pose, slot, poses.buffer())
        else {
            continue;
        };
        let points = &published.0;
        if !points.opaque()
            || !world.affine().is_finite()
            || points.required_matrices() as usize > pose.active()
        {
            continue;
        }
        if let Some(row) =
            GpuCloudInstance::new(world, u32::from(slot.index()), points.point_offset(), style)
        {
            draws.ready.insert(
                entity,
                ExtendedDraw {
                    points: points.clone(),
                    poses: page.clone(),
                    row,
                    slot: slot.index(),
                    active: pose.active(),
                },
            );
        }
    }
}
fn upload(
    mut draws: ResMut<ExtendedDraws>,
    pages: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
) {
    draws.uploads.write(&pages, &queue);
}
