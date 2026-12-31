//! One provider per opted-in Ultra camera. The main pass has already
//! rasterised both private pages against opaque depth. Bind them in place.
use super::{Views, pipelines::Slot};
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayout, BlendState, ColorTargetState,
            CommandEncoder, MultisampleState, RawFragmentState, RawRenderPipelineDescriptor,
            RawVertexState, RenderPassDescriptor, RenderPipeline, ShaderModuleDescriptor,
            ShaderSource, TextureFormat,
        },
        renderer::RenderDevice,
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};
use bevy_msaa_oit::experimental::{Bindings, FragmentProvider, Gather, ResolveShader, Standalone};
use std::sync::atomic::Ordering::Relaxed;

#[derive(Component)]
pub(super) struct Pair(pub RenderPipeline);

impl FragmentProvider for Pair {
    const BINDINGS: Bindings = Bindings {
        last: 3,
        storage: 2,
    };
    const GATHER: Gather = |world, id, _, layout| bind(world, id, layout);
    const STANDALONE: Standalone = standalone;

    fn shader() -> String {
        include_str!("pair.wgsl").into()
    }
}

fn bind(world: &World, id: Entity, layout: &BindGroupLayout) -> BindGroup {
    let passes = &world.resource::<Views>().states[&id].passes;
    // An optional opaque batch precedes the two private passes.
    let [.., a, b] = passes.as_slice() else {
        unreachable!()
    };
    let group = world.resource::<RenderDevice>().create_bind_group(
        "Ultra OIT surfaces",
        layout,
        &BindGroupEntries::sequential((
            a.buffers[&Slot::Output].as_entire_binding(),
            b.buffers[&Slot::Output].as_entire_binding(),
            a.buffers[&Slot::Opacity].as_entire_binding(),
            b.buffers[&Slot::Opacity].as_entire_binding(),
        )),
    );
    for actor in [a, b] {
        actor.composed.fetch_add(1, Relaxed);
    }
    group
}

fn standalone(world: &World, id: Entity, encoder: &mut CommandEncoder) {
    let (Some(Pair(pipeline)), Some(target), Some(depth)) = (
        world.get::<Pair>(id),
        world.get::<ViewTarget>(id),
        world.get::<ViewDepthStencilTexture>(id),
    ) else {
        return;
    };
    let scene = world.resource::<RenderDevice>().create_bind_group(
        "Ultra OIT scene",
        &pipeline.get_bind_group_layout(0).into(),
        &BindGroupEntries::with_indices(((1, &depth.attachment.texture.default_view),)),
    );
    let actors = bind(world, id, &pipeline.get_bind_group_layout(1).into());
    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Composite two fading actors"),
        color_attachments: &[Some(target.get_color_attachment())],
        ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &*scene, &[]);
    pass.set_bind_group(1, &*actors, &[]);
    pass.draw(0..3, 0..1);
}

pub(super) fn pipeline(device: &RenderDevice) -> RenderPipeline {
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Ultra OIT pair"),
        source: ShaderSource::Wgsl(ResolveShader::Mixed(&Pair::shader()).source()),
    });
    device.create_render_pipeline(&RawRenderPipelineDescriptor {
        label: Some("Ultra OIT pair"),
        layout: None,
        vertex: RawVertexState {
            module: &module,
            entry_point: Some("fullscreen"),
            buffers: &[],
            compilation_options: default(),
        },
        fragment: Some(RawFragmentState {
            module: &module,
            entry_point: Some("pair"),
            compilation_options: default(),
            targets: &[Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: default(),
            })],
        }),
        primitive: default(),
        depth_stencil: None,
        multisample: MultisampleState {
            count: 4,
            ..default()
        },
        multiview_mask: None,
        cache: None,
    })
}

#[test]
fn validate_pair_and_mixed_entries() {
    let source = ResolveShader::Mixed(&Pair::shader()).source();
    let module = naga::front::wgsl::parse_str(&source).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
