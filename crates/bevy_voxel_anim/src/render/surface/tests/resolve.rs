//! Isolate native 4x sRGB resolve from surface ownership and compositing.
use bevy::{
    prelude::*,
    render::{
        RenderApp,
        render_resource::*,
        renderer::{RenderAdapterInfo, RenderDevice, RenderQueue},
    },
};

const SIZE: u32 = 256;
const BYTES: u32 = SIZE * SIZE * 4;
const SRGB: TextureFormat = TextureFormat::Rgba8UnormSrgb;

#[test]
#[ignore = "requires an adapter with 4x MSAA"]
fn compare_srgb_resolves() {
    let app = super::headless();
    let world = app.sub_app(RenderApp).world();
    let adapter = world.resource::<RenderAdapterInfo>();
    eprintln!("{} {:?}", adapter.name, adapter.backend);
    let device = world.resource::<RenderDevice>();
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("fixed sample resolve"),
        source: ShaderSource::Wgsl(include_str!("resolve.wgsl").into()),
    });
    let pipeline = |entry, count, targets: &[Option<ColorTargetState>]| {
        device.create_render_pipeline(&RawRenderPipelineDescriptor {
            label: Some(entry),
            layout: None,
            vertex: RawVertexState {
                module: &shader,
                entry_point: Some("triangle"),
                compilation_options: default(),
                buffers: &[],
            },
            fragment: Some(RawFragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: default(),
                targets,
            }),
            multisample: MultisampleState { count, ..default() },
            primitive: default(),
            depth_stencil: None,
            multiview_mask: None,
            cache: None,
        })
    };
    let color = |format, blend| {
        Some(ColorTargetState {
            format,
            blend,
            write_mask: default(),
        })
    };
    let outputs = [color(SRGB, None), color(TextureFormat::Rgba8Unorm, None)];
    let wall = pipeline("wall", 4, &[color(SRGB, None)]);
    let check = pipeline("check", 1, &outputs);
    for (entry, instances) in [("pattern", 4), ("per_sample", 1)] {
        for blend in [Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), None] {
            let pattern = pipeline(entry, 4, &[color(SRGB, blend)]);
            eprintln!("testing {entry} with blending = {}", blend.is_some());
            for _ in 0..4 {
                compare(world, &pattern, &check, instances, &wall);
            }
        }
    }
}

fn compare(
    world: &World,
    pattern: &RenderPipeline,
    check: &RenderPipeline,
    instances: u32,
    wall: &RenderPipeline,
) {
    let device = world.resource::<RenderDevice>();
    let size = Extent3d {
        width: SIZE,
        height: SIZE,
        depth_or_array_layers: 1,
    };
    let texture = |format, sample_count, usage| {
        device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | usage,
            view_formats: &[],
        })
    };
    let source = texture(SRGB, 4, TextureUsages::TEXTURE_BINDING);
    let samples = source.create_view(&default());
    let render_only = texture(SRGB, 4, TextureUsages::empty()).create_view(&default());
    let targets = [SRGB, SRGB, TextureFormat::Rgba8Unorm, SRGB].map(|format| {
        texture(
            format,
            1,
            TextureUsages::COPY_SRC | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        )
    });
    let [native, explicit, blues, control] = targets.each_ref().map(|t| t.create_view(&default()));
    let staging = device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(BYTES) * 4,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(
        "resolve samples",
        &check.get_bind_group_layout(0).into(),
        &BindGroupEntries::single(&samples),
    );
    // Reuse these attachments across frames, as in the two-camera fixture.
    for _ in 0..64 {
        let mut encoder = device.create_command_encoder(&default());
        let attachment = |view, resolve_target, load| {
            Some(RenderPassColorAttachment {
                view,
                resolve_target,
                depth_slice: None,
                ops: Operations {
                    load,
                    store: StoreOp::Store,
                },
            })
        };
        // Match the surface pass loading a previously rendered and resolved scene.
        let clear = LoadOp::Clear(default());
        for load in [clear, LoadOp::Load] {
            for (src, dst) in [(&samples, &native), (&render_only, &control)] {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &[attachment(src, Some(dst), load)],
                    ..default()
                });
                if matches!(load, LoadOp::Load) {
                    pass.set_pipeline(pattern);
                    pass.draw(0..3, 0..instances);
                } else {
                    pass.set_pipeline(wall);
                    pass.draw(0..3, 0..1);
                }
            }
            world.resource::<RenderQueue>().submit([encoder.finish()]);
            encoder = device.create_command_encoder(&default());
        }
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[
                    attachment(&explicit, None, clear),
                    attachment(&blues, None, clear),
                ],
                ..default()
            });
            pass.set_pipeline(check);
            pass.set_bind_group(0, &*group, &[]);
            pass.draw(0..3, 0..1);
        }
        readback(world, encoder, &targets, &staging);
    }
}

fn readback(world: &World, mut encoder: CommandEncoder, targets: &[Texture; 4], staging: &Buffer) {
    let device = world.resource::<RenderDevice>();
    for (i, target) in targets.iter().enumerate() {
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: staging,
                layout: TexelCopyBufferLayout {
                    offset: u64::from(BYTES) * i as u64,
                    bytes_per_row: Some(SIZE * 4),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
    }
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let data = staging.slice(..).get_mapped_range().unwrap();
    let (buffers, control) = data.split_at(BYTES as usize * 3);
    let (native, rest) = buffers.split_at(BYTES as usize);
    let (explicit, blues) = rest.split_at(BYTES as usize);
    verify(native, control, explicit, blues);
    drop(data);
    staging.unmap();
}

fn verify(native: &[u8], control: &[u8], explicit: &[u8], blues: &[u8]) {
    for (p, lanes) in blues.as_chunks::<4>().0.iter().enumerate() {
        let n = ((p % SIZE as usize + p / SIZE as usize) / 31) % 5;
        for (i, &b) in lanes.iter().enumerate() {
            assert!(
                b.abs_diff(if i < n { 128 } else { 0 }) <= 2,
                "pixel {p} sample {i}: {b}"
            );
        }
        let blue = 4 * p + 2;
        // n samples at 0.5, the others at zero. Rounding 255 * sRGB(n / 8)
        // and averaging n encoded bytes of 188 give different edge colours.
        let linear = [0, 99, 137, 165, 188][n];
        let encoded = [0, 47, 94, 141, 188][n];
        for (path, b) in [
            ("explicit", explicit[blue]),
            ("native", native[blue]),
            ("render-only", control[blue]),
        ] {
            assert!(
                b.abs_diff(linear) <= 2,
                "{path} pixel {p}, {n} blue samples: {b}, expected {linear}, encoded average {encoded}"
            );
        }
    }
}
