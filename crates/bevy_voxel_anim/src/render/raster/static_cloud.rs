//! Private 3C fixture. One opaque `PositionColour` draw per Ultra view.
use super::{Inputs, Issue, Partition, layout::Pages};
use crate::{
    BillboardDraw, SkinnedUniforms,
    point_pool::{Lease, PageUploads, Pool},
    render::{
        GpuCloudInstance,
        glow::Surface,
        input::{CloudDeformation, CloudInput},
    },
};
use bevy::{
    ecs::entity::EntityHashMap,
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems,
        render_asset::{RenderAssets, prepare_assets},
        render_resource::Buffer,
        renderer::{RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_world::RenderEntity,
        view::RenderVisibleEntities,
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
    points: Lease<PositionColour>,
    row: GpuCloudInstance,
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
    pool: Extract<Res<Geometry>>,
    mut uploads: ResMut<Uploads>,
    pages: Extract<Res<Assets<ShaderBuffer>>>,
    mut clouds: ResMut<Clouds>,
    draws: Extract<Query<StaticSource>>,
) {
    uploads.collect(&pool.0);
    clouds.0.clear();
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
        if let Ok(row) = input.gpu_row(&pages) {
            clouds.0.insert(
                entity,
                Cloud {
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

impl Inputs<'_, '_> {
    pub(super) fn static_batch(
        &self,
        visible: &RenderVisibleEntities,
        entity: Entity,
        cloud: &Cloud,
    ) -> Result<(Pages<&Buffer>, Partition), Issue> {
        let members = visible.get::<BillboardDraw>().ok_or(Issue::Subject)?;
        if members.entities_cpu_culling.len() != 1 || !cloud.points.opaque() {
            return Err(Issue::Subject);
        }
        self.static_uploads
            .as_ref()
            .and_then(|u| u.ready_page(&cloud.points, &self.pages))
            .ok_or(Issue::Pending)?;
        let points = &self
            .pages
            .get(cloud.points.id())
            .ok_or(Issue::Pending)?
            .buffer;
        let layout = self
            .registry
            .get::<super::registry::StaticCloud>()
            .ok_or(Issue::Pipeline)?;
        let mut batch = Partition {
            source: layout
                .bind(&cloud.points, super::registry::NoPose)
                .map_err(|_| Issue::Subject)?,
            selection: default(),
            rows: vec![],
            counts: vec![],
            private: vec![],
            hidden: 0,
        };
        batch.rows.push(cloud.row);
        batch
            .counts
            .push(u32::try_from(cloud.points.point_count()).map_err(|_| Issue::Extent)?);
        self.selection
            .consider(&mut batch.selection, entity, Surface::Opaque(0));
        Ok((
            Pages {
                points,
                poses: None,
            },
            batch,
        ))
    }
}

/// Audit this isolated example's main and render worlds after readback or teardown.
pub fn verified(app: &App, active: bool) -> bool {
    use super::pipelines::Slot;
    let render = app.sub_app(RenderApp).world();
    let views = render.resource::<super::Views>();
    let expected = usize::from(active);
    if render.resource::<Clouds>().0.len() != expected
        || views.states.len() != expected
        || app.world().resource::<Assets<ShaderBuffer>>().len() != expected
    {
        return false;
    }
    views.states.values().all(|layers| {
        let [pass] = layers.passes.as_slice() else {
            return false;
        };
        let unused = |slot| matches!(slot, Slot::Poses | Slot::Jobs | Slot::Centres);
        pass.reservation.inputs.poses.is_none()
            && pass.reservation.layout.jobs == 0
            && !pass.buffers.keys().any(|&slot| unused(slot))
            && pass
                .ready
                .stages
                .iter()
                .all(|(_, bindings, _)| !bindings.iter().any(|&(_, slot, _)| unused(slot)))
    })
}
