//! Specialise the billboard pipeline for the camera's mesh view and render target.
use super::{bindings, instances};
use bevy::{
    core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT,
    pbr::{MeshPipeline, MeshPipelineKey},
    prelude::*,
    render::{
        render_resource::{
            BindGroupLayoutDescriptor, CompareFunction, DepthStencilState, FragmentState,
            MultisampleState, RenderPipelineDescriptor, SpecializedRenderPipeline, VertexState,
        },
        renderer::RenderDevice,
    },
};

#[derive(Resource)]
pub(super) struct BillboardPipeline {
    mesh: MeshPipeline,
    shader: Handle<Shader>,
    pub(super) instance_layout: BindGroupLayoutDescriptor,
    pub(super) instance_limit: usize,
    pub(super) storage: BindGroupLayoutDescriptor,
}

pub(super) fn init_pipeline(
    mut commands: Commands,
    mesh: Res<MeshPipeline>,
    server: Res<AssetServer>,
    device: Res<RenderDevice>,
) {
    let instance_limit = instances::capacity(&device);
    if instance_limit == 0 {
        error!("Insufficient vertex storage bindings or buffer space for voxel characters");
    }
    commands.insert_resource(BillboardPipeline {
        mesh: mesh.clone(),
        shader: super::billboard_shader(&server),
        instance_layout: instances::layout(),
        instance_limit,
        storage: bindings::layout(),
    });
}

impl SpecializedRenderPipeline for BillboardPipeline {
    type Key = MeshPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let view = self.mesh.get_view_layout(key.into());
        RenderPipelineDescriptor {
            label: Some("voxel billboard shared index buffer".into()),
            layout: vec![
                view.main_layout,
                view.binding_array_layout,
                self.instance_layout.clone(),
                self.storage.clone(),
            ],
            vertex: VertexState {
                shader: self.shader.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                targets: vec![Some(key.target_format().into())],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState {
                count: key.msaa_samples(),
                ..default()
            },
            ..default()
        }
    }
}
