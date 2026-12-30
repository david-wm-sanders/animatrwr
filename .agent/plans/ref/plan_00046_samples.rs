// Temporary 3C hook in render/glow.rs, after the live halo pass.
// Replay its exact draws to transparent black using the same scene depth.
// Bevy's own MSAA colour attachment only has RENDER_ATTACHMENT usage.
use super::*;
use bevy::render::render_resource::*;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

/// Arm a single replay from the supervised viewer fixture.
pub static REQUEST: AtomicBool = AtomicBool::new(false);
/// Readback staging for that replay.
pub static RESULT: Mutex<Option<Buffer>> = Mutex::new(None);

pub(super) fn record(
    glow: &Pass,
    ctx: &mut RenderContext,
    device: &RenderDevice,
    depth: &ViewDepthStencilTexture,
    ink: &Buffer,
    group: &BindGroup,
) {
    if !REQUEST.swap(false, Ordering::Relaxed) {
        return;
    }
    let size = depth.texture().size();
    assert_eq!(
        (size.width, size.height, depth.texture().sample_count()),
        (800, 600, 4)
    );
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("3C sample replay"),
        size,
        mip_level_count: 1,
        sample_count: 4,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba16Float,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&default());
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("3C replay"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(default()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some({
                // The pair fragment shader also samples this attachment.
                let mut attachment = depth.get_attachment(StoreOp::Store);
                attachment.depth_ops = None;
                attachment
            }),
            ..default()
        });
        pass.set_render_pipeline(&glow.present);
        pass.set_bind_group(0, group, &[]);
        for (layer, field) in (0_u32..).zip(std::iter::once(&glow.first).chain(&glow.second)) {
            let r = field.rect;
            pass.set_scissor_rect(r.min.x, r.min.y, r.width(), r.height());
            pass.draw(0..3, layer..layer + 1);
        }
    }
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("3C extract"),
        source: ShaderSource::Wgsl(
            r#"
@group(0) @binding(0) var colour: texture_multisampled_2d<f32>;
@group(0) @binding(1) var scene: texture_depth_multisampled_2d;
@group(0) @binding(2) var<storage, read> ink: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> out: array<vec4<u32>>;
@compute @workgroup_size(8,8)
fn extract(@builtin(global_invocation_id) p: vec3<u32>) {
    let tile = (p.y/8u)*100u + p.x/8u;
    for (var i = 0u; i < 4u; i++) {
        let at = (tile*64u + (p.y%8u)*8u + p.x%8u)*4u + i;
        let c = textureLoad(colour, vec2<i32>(p.xy), i32(i));
        let z = textureLoad(scene, vec2<i32>(p.xy), i32(i));
        // 0 clear, 1 unselected ink, 2/3 selected. Flag bad depth decoding
        // separately so an owner bit leaking into the depth cannot pass.
        let hit = ink[at];
        var owner = select(0u, 1u+(hit.x>>30u), hit.y != 0u);
        if owner != 0u && (hit.x & 0x3fffffffu) != bitcast<u32>(z) { owner = 4u; }
        // Both cyan and blue place the panda's full contribution in blue.
        out[(p.y*800u+p.x)*4u+i] = vec4<u32>(bitcast<vec3<u32>>(vec3<f32>(c.rb,z)), owner);
    }
}
"#
            .into(),
        ),
    });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("extract"),
        compilation_options: default(),
        cache: None,
    });
    let size = 800 * 600 * 4 * 16;
    let buffer = |usage| {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let output = buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC);
    let staging = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let bindings = device.create_bind_group(
        "3C readback",
        &BindGroupLayout::from(pipeline.get_bind_group_layout(0)),
        &BindGroupEntries::sequential((
            &view,
            &depth.attachment.texture.default_view,
            ink.as_entire_binding(),
            output.as_entire_binding(),
        )),
    );
    let encoder = ctx.command_encoder();
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &*bindings, &[]);
        pass.dispatch_workgroups(100, 75, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, size);
    assert!(RESULT.lock().unwrap().replace(staging).is_none());
}
