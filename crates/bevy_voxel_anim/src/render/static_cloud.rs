//! Opaque static inputs shared by the billboard and raster strategies.
pub use super::raster::static_cloud::verified;
use crate::{
    BillboardDraw, SkinnedUniforms,
    point_pool::{Lease, PageUploads, Pool},
    render::{
        GpuCloudInstance,
        input::{CloudDeformation, CloudInput},
    },
};
use bevy::{
    ecs::entity::EntityHashMap,
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems,
        render_asset::{RenderAssets, prepare_assets},
        renderer::{RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_world::RenderEntity,
    },
};

/// Matches the static projector's vec3 plus one packed linear RGBA8 word.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PositionColour {
    /// Local coordinates in world units.
    pub position: [f32; 3],
    /// Linear R, G, B, A in increasing byte order.
    pub colour: u32,
}
const _: () = assert!(size_of::<PositionColour>() == 16);

#[derive(Component)]
struct StaticDraw(Lease<PositionColour>);
#[derive(Resource, Default)]
/// Independent pages for the static example.
pub struct Geometry(Pool<PositionColour>);

impl Geometry {
    /// Retain the caller's boxed records without repacking them.
    /// # Errors
    /// Returns the pool error for empty or oversized inputs.
    pub fn allocate(
        &mut self,
        device: &RenderDevice,
        pages: &mut Assets<ShaderBuffer>,
        points: Box<[PositionColour]>,
    ) -> Result<impl Bundle + use<>, crate::AllocationError> {
        let limits = device.limits();
        self.0.configure_renderer(
            limits.max_buffer_size,
            limits.max_storage_buffer_binding_size,
        );
        let point_count = points.len();
        let opaque = points
            .iter()
            .all(|p| p.colour >> 24 == 255 && Vec3::from(p.position).is_finite());
        let lease = self.0.insert(point_count, pages, || (points, opaque, 0))?;
        Ok((BillboardDraw { point_count }, StaticDraw(lease)))
    }
}

pub(super) type Uploads = PageUploads<PositionColour>;
pub(super) struct Cloud {
    pub(super) layout: super::registry::LayoutId,
    pub(super) points: Lease<PositionColour>,
    pub(super) row: GpuCloudInstance,
}
#[derive(Default, Resource)]
pub(super) struct Clouds(pub EntityHashMap<Cloud>);

type StaticSource = (
    RenderEntity,
    &'static StaticDraw,
    &'static GlobalTransform,
    &'static SkinnedUniforms,
    &'static ViewVisibility,
);

fn extract(
    registry: Res<super::registry::Registry>,
    mut table: ResMut<crate::render::instances::CloudInstanceTable>,
    pool: Extract<Res<Geometry>>,
    mut uploads: ResMut<Uploads>,
    pages: Extract<Res<Assets<ShaderBuffer>>>,
    mut clouds: ResMut<Clouds>,
    draws: Extract<Query<StaticSource>>,
) {
    uploads.collect(&pool.0);
    clouds.0.clear();
    let Some(handle) = registry.get::<super::registry::StaticCloud>() else {
        return;
    };
    for (entity, draw, world_from_local, appearance, visible) in &draws {
        if !visible.get() {
            continue;
        }
        let input = CloudInput {
            points: &draw.0,
            deformation: CloudDeformation::Static,
            world_from_local,
            appearance,
        };
        if let Ok(row) = input.gpu_row(&pages)
            && let Ok(layout) = handle.bind(input.points, super::registry::NoPose)
        {
            if input.points.opaque() {
                table.request(entity, row);
            }
            clouds.0.insert(
                entity,
                Cloud {
                    layout,
                    points: input.points.clone(),
                    row,
                },
            );
        }
    }
}

fn upload(
    mut uploads: ResMut<Uploads>,
    pages: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
) {
    uploads.write(&pages, &queue);
}

/// Install after `VoxelAnimPlugin` in the static example.
pub struct StaticCloudPlugin;
impl Plugin for StaticCloudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Geometry>()
            .sub_app_mut(RenderApp)
            .init_resource::<Clouds>()
            .init_gpu_resource::<crate::render::static_draw::Bindings>()
            .add_systems(
                Render,
                crate::render::static_draw::prepare.in_set(RenderSystems::PrepareBindGroups),
            )
            .init_gpu_resource::<Uploads>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Render,
                upload
                    .in_set(RenderSystems::QueueMeshes)
                    .after(prepare_assets::<GpuShaderBuffer>),
            );
    }
}
