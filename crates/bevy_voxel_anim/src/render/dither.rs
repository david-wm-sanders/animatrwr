//! Ordered coverage for Classic draws without a private surface compositor.
//! Only cameras with nearby actors need an instance buffer. Both layers use
//! the original `first_instance = 2 * slot`, including GPU-built commands.
use super::{BillboardDraw, BillboardPipeline, instances, skinning};
use crate::{BillboardCapture, VoxelCameraFade, VoxelCameraFadeRange, proximity::CameraCapsule};
use bevy::{
    ecs::{entity::EntityHashMap, system::SystemParam},
    mesh::VertexBufferLayout,
    pbr::{MeshPipelineKey, ViewKeyCache},
    platform::collections::HashMap,
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderSystems,
        render_phase::TrackedRenderPass,
        render_resource::{
            BufferUsages, CachedRenderPipelineId, PipelineCache, RawBufferVec, RenderPipeline,
            RenderPipelineDescriptor, SpecializedRenderPipeline, VertexAttribute, VertexFormat,
            VertexStepMode,
        },
        renderer::{RenderDevice, RenderQueue},
        sync_world::RenderEntity,
        view::ExtractedView,
    },
};

pub(super) fn register(render: &mut SubApp) {
    render
        .init_gpu_resource::<Views>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            prepare
                .after(instances::prepare)
                .in_set(RenderSystems::PrepareBindGroups),
        );
}

#[derive(Default, Resource)]
pub(super) struct Views {
    cameras: EntityHashMap<CameraFade>,
    pipelines: HashMap<(MeshPipelineKey, bool), CachedRenderPipelineId>,
}

impl Views {
    pub(super) fn get(&self, camera: Entity) -> Option<&CameraFade> {
        self.cameras.get(&camera)
    }
}

#[derive(Default)]
pub(super) struct CameraFade {
    nearby: Vec<(Entity, f32)>,
    instances: Option<RawBufferVec<[f32; 2]>>,
    direct: Option<RenderPipeline>,
    posed: Option<RenderPipeline>,
}

impl CameraFade {
    #[cfg(test)]
    pub(super) fn instance_bytes(&self) -> u64 {
        self.instances
            .as_ref()
            .and_then(|rows| rows.buffer())
            .map_or(0, |buffer| buffer.size())
    }

    #[cfg(test)]
    pub(super) fn ready(&self, path: crate::VoxelPath) -> bool {
        match path {
            crate::VoxelPath::VertexDirect => self.direct.is_some(),
            crate::VoxelPath::GpuIndirect => self.posed.is_some(),
            _ => false,
        }
    }

    fn bind<'a>(
        &'a self,
        pass: &mut TrackedRenderPass<'a>,
        posed: bool,
    ) -> Option<&'a RenderPipeline> {
        if self.nearby.is_empty() {
            return None;
        }
        let pipeline = if posed { &self.posed } else { &self.direct }.as_ref()?;
        pass.set_vertex_buffer(0, self.instances.as_ref()?.buffer()?.slice(..));
        Some(pipeline)
    }
}

/// Fall back to the ordinary opaque pipeline while the matching fade variant compiles.
pub(super) fn set_pipeline<'a>(
    pass: &mut TrackedRenderPass<'a>,
    pipeline: &'a RenderPipeline,
    fade: Option<&'a CameraFade>,
    posed: bool,
) {
    let selected = fade.and_then(|f| f.bind(pass, posed)).unwrap_or(pipeline);
    pass.set_render_pipeline(selected);
}

type CameraInput = (
    RenderEntity,
    &'static GlobalTransform,
    Option<&'static VoxelCameraFadeRange>,
);
type CapsuleInput = (
    RenderEntity,
    &'static CameraCapsule,
    &'static GlobalTransform,
);
type CameraFilter = (
    With<Camera3d>,
    With<VoxelCameraFade>,
    Without<BillboardCapture>,
);

fn extract(
    cameras: Extract<Query<CameraInput, CameraFilter>>,
    capsules: Extract<Query<CapsuleInput, With<BillboardDraw>>>,
    mut views: ResMut<Views>,
) {
    views
        .cameras
        .retain(|&camera, _| cameras.iter().any(|(id, ..)| id == camera));
    for view in views.cameras.values_mut() {
        view.nearby.clear();
        view.direct = None;
        view.posed = None;
    }
    for (camera, eye, range) in &cameras {
        let view = views.cameras.entry(camera).or_default();
        for (draw, capsule, world) in &capsules {
            let distance = capsule.distance(world, eye.translation());
            let opacity = capsule.range(world, range).opacity(distance);
            if opacity < 1. {
                view.nearby.push((draw, opacity));
            }
        }
    }
}

fn variant(mut descriptor: RenderPipelineDescriptor) -> RenderPipelineDescriptor {
    descriptor.vertex.buffers.push(VertexBufferLayout {
        array_stride: size_of::<f32>() as u64,
        step_mode: VertexStepMode::Instance,
        attributes: vec![VertexAttribute {
            format: VertexFormat::Float32,
            offset: 0,
            shader_location: 0,
        }],
    });
    descriptor.vertex.shader_defs.push("CAMERA_DITHER".into());
    if let Some(fragment) = &mut descriptor.fragment {
        fragment.shader_defs.push("CAMERA_DITHER".into());
    }
    descriptor
}

#[derive(SystemParam)]
struct Pipelines<'w> {
    keys: Res<'w, ViewKeyCache>,
    billboard: Res<'w, BillboardPipeline>,
    skin: Option<Res<'w, skinning::Pipelines>>,
    cache: Res<'w, PipelineCache>,
}

fn prepare(
    mut views: ResMut<Views>,
    cameras: Query<&ExtractedView>,
    table: Res<instances::CloudInstanceTable>,
    input: Pipelines,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Views {
        cameras: fades,
        pipelines,
    } = &mut *views;
    for (&camera, fade) in fades {
        let Ok(view) = cameras.get(camera) else {
            continue;
        };
        let Some(&key) = input.keys.get(&view.retained_view_entity) else {
            continue;
        };
        let mut ready = |skin: Option<&skinning::Pipelines>| {
            let id = pipelines.entry((key, skin.is_some())).or_insert_with(|| {
                let descriptor = match skin {
                    Some(s) => s.posed_descriptor(&input.billboard, key),
                    None => input.billboard.specialize(key),
                };
                input.cache.queue_render_pipeline(variant(descriptor))
            });
            input.cache.get_render_pipeline(*id).cloned()
        };
        fade.direct = ready(None);
        if let Some(skin) = &input.skin {
            fade.posed = ready(Some(skin));
        }
        // Warm variants before entering the fade band. No instance upload
        // or dithered shader is needed while everything is opaque.
        if fade.nearby.is_empty() {
            continue;
        }
        let instances = fade
            .instances
            .get_or_insert_with(|| RawBufferVec::new(BufferUsages::VERTEX));
        let rows = instances.values_mut();
        rows.clear();
        rows.resize(table.slot_count(), [1.; 2]);
        for &(draw, opacity) in &fade.nearby {
            if let Some(slot) = table.slot(draw) {
                rows[slot as usize] = [opacity; 2];
            }
        }
        if !rows.is_empty() {
            instances.write_buffer(&device, &queue);
        }
    }
}

#[cfg(test)]
#[test]
fn coverage_is_per_camera_and_drops_disabled_or_capture_views() {
    use bevy::{ecs::system::RunSystemOnce, render::MainWorld};

    let mut model = crate::plugin_tests::arm();
    model.rest_particle_positions = vec![Vec3::ZERO];
    model.points[0].position = bevy_rwr_assets::VoxelPosition::new(0, 0, 22).unwrap();
    let bounds = crate::BoneBounds::new(&model.points);
    let mut main = MainWorld::default();
    let mut render = World::new();
    let draw = render.spawn_empty().id();
    main.spawn((
        RenderEntity::from(draw),
        BillboardDraw { point_count: 1 },
        crate::proximity::from_model(&model, &bounds),
        GlobalTransform::IDENTITY,
    ));
    let mut camera = |z| {
        let view = render.spawn_empty().id();
        let entity = main
            .spawn((
                Camera3d::default(),
                RenderEntity::from(view),
                VoxelCameraFade,
                GlobalTransform::from_translation(Vec3::Z * z),
            ))
            .id();
        (entity, view)
    };
    let (a, hidden) = camera(12.);
    let (b, partial) = camera(12.);
    // At 30 the automatic 20–40 fade is halfway, while explicit 15–30 is opaque.
    let (_, automatic) = camera(30.);
    let (c, opaque) = camera(30.);
    main.entity_mut(c).insert(VoxelCameraFadeRange::default());
    main.entity_mut(b)
        .insert(VoxelCameraFadeRange::new(4., 20.).unwrap());
    render.init_resource::<Views>();
    render.insert_resource(main);
    render.run_system_once(extract).unwrap();
    let views = render.resource::<Views>();
    assert_eq!(views.cameras[&hidden].nearby, [(draw, 0.)]);
    assert_eq!(views.cameras[&partial].nearby, [(draw, 0.5)]);
    assert_eq!(views.cameras[&automatic].nearby, [(draw, 0.5)]);
    assert_eq!(views.cameras[&opaque].nearby, []);
    let mut main = render.resource_mut::<MainWorld>();
    main.entity_mut(a).remove::<VoxelCameraFade>();
    main.entity_mut(b).insert(BillboardCapture::new(draw));
    render.run_system_once(extract).unwrap();
    let views = render.resource::<Views>();
    assert!(views.get(hidden).is_none());
    assert!(views.get(partial).is_none());
}
