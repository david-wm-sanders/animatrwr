//! Replay captured winner pages. The transparent draw is a depth check
//! for 9.2, independent of the future live Transparent3d queue.
use super::*;
use bevy::render::render_resource::{BindGroup as Group, RenderPipeline};

pub(super) fn verify(app: &mut App, cam: Entity, solid: &Audit, ghost: &Audit) {
    let (gpu, view) = state(app, cam);
    let device = gpu.0.wgpu_device();
    let buffer = |bytes: &[u8]| {
        gpu.0
            .create_buffer_with_data(&bevy::render::render_resource::BufferInitDescriptor {
                label: None,
                contents: bytes,
                usage: wgpu::BufferUsages::STORAGE,
            })
    };
    let surface = &view.surface;
    let heads = &view.runner.stream.live.heads;
    let empty = buffer(&vec![0; usize::try_from(heads.size()).unwrap()]);
    let page = buffer(bytemuck::cast_slice(&solid.saved));
    let opaque = surface.replay_group(device, &surface.pipeline, heads, &page);
    let blank = surface.replay_group(device, &surface.pipeline, &empty, &page);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(include_str!("../../view.wgsl").into()),
    });
    let fade = Surface::presentation(gpu, &shader, view.key, true);
    let layer = surface.replay_group(device, &fade, heads, &view.runner.stream.saved);
    let targets = Targets::new(device, view.key.format);
    let mut encoder = gpu.0.create_command_encoder(&default());
    targets.draw(
        &mut encoder,
        None,
        &[(&surface.pipeline, &opaque), (&fade, &layer)],
    );
    let pixels = targets.read(gpu, encoder);
    check_blend(&pixels, solid, ghost);
    targets.measure(gpu, &surface.pipeline, &blank, &opaque);
    ties(app, cam, ghost);
}

// Replace scene depth with the winner's own bits, then one representable
// step closer. Tests the actual packed kernel independently of triangle
// interpolation or a driver's rasterisation of coplanar mesh edges.
fn ties(app: &mut App, cam: Entity, reference: &Audit) {
    let id = render_id(app, cam);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_scope(|world, mut views: Mut<Views>| {
            let state = views.states.get_mut(&id).unwrap();
            let pipes = &world.resource::<Host>().pipes;
            let gpu = &pipes.renderer.gpu;
            let (transform, pose) = world.resource::<Inputs>().actors.values().next().unwrap();
            let mut wall = reference.scene.clone();
            for delta in [0, 1] {
                for (i, z) in wall.iter_mut().enumerate() {
                    let hit = reference.raw[slot(i / 4, i % 4)];
                    if hit[1] != 0 {
                        *z = hit[0] + delta;
                    }
                }
                gpu.1.write_buffer(
                    &state.runner.stream.live.opaque_depth,
                    0,
                    bytemuck::cast_slice(&wall),
                );
                gpu.1.submit([state.record(pipes, *transform, pose)]);
                let hits = words::<Pair>(gpu, state.runner.stream.live.raw_winners());
                if delta == 0 {
                    assert!(
                        hits.iter().eq(&reference.raw),
                        "exact scene ties changed ownership"
                    );
                } else {
                    assert!(hits.iter().all(|hit| hit[1] == 0));
                }
            }
        });
}

fn check_blend(pixels: &[[u16; 4]], solid: &Audit, ghost: &Audit) {
    let (mut behind, mut front) = (0, 0);
    let mut worst = 0f32;
    for (p, pixel) in pixels.iter().enumerate() {
        let mut expected = Vec3::ZERO;
        for s in 0..4 {
            let i = slot(p, s);
            let [_, bg] = solid.saved[i];
            let [z, fg] = ghost.saved[i];
            let unpack = |rgba: u32| Vec4::from_array(rgba.to_le_bytes().map(f32::from)) / 255.;
            let mut rgb = unpack(bg).truncate();
            if fg != 0 {
                if z >= solid.result[p * 4 + s] {
                    let colour = unpack(fg);
                    rgb = rgb.lerp(colour.truncate(), 0.5 * colour.w);
                    front += usize::from(bg != 0);
                } else {
                    behind += 1;
                }
            }
            expected += rgb * 0.25;
        }
        let actual = Vec4::from_array(pixel.map(|x| half::f16::from_bits(x).to_f32())).truncate();
        worst = worst.max((expected - actual).abs().max_element());
    }
    eprintln!("ghost,front={front},behind={behind},max_error={worst}");
    assert!(behind > 100 && front > 100 && worst < 0.002);
}

struct Targets {
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::Texture,
    output: wgpu::TextureView,
}

impl Targets {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let texture = |format, sample_count| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SIZE.x,
                    height: SIZE.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | if sample_count == 1 {
                        wgpu::TextureUsages::COPY_SRC
                    } else {
                        wgpu::TextureUsages::empty()
                    },
                view_formats: &[],
            })
        };
        assert_eq!(format, wgpu::TextureFormat::Rgba16Float);
        let resolved = texture(format, 1);
        Self {
            colour: texture(format, 4).create_view(&default()),
            depth: texture(wgpu::TextureFormat::Depth32Float, 4).create_view(&default()),
            output: resolved.create_view(&default()),
            resolved,
        }
    }

    fn draw(
        &self,
        e: &mut Encoder,
        stamp: Option<wgpu::RenderPassTimestampWrites<'_>>,
        draws: &[(&RenderPipeline, &Group)],
    ) {
        let mut pass = e.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Isolated composition"),
            timestamp_writes: stamp,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.colour,
                depth_slice: None,
                resolve_target: Some(&self.output),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        for &(pipeline, group) in draws {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &**group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn read(&self, gpu: &RenderResources, mut e: Encoder) -> Vec<[u16; 4]> {
        let result = gpu.0.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE.x * SIZE.y) * 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        e.copy_texture_to_buffer(
            self.resolved.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &result,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(8 * SIZE.x),
                    rows_per_image: None,
                },
            },
            self.resolved.size(),
        );
        gpu.1.submit([e.finish()]);
        words(gpu, &result)
    }

    fn measure(
        &self,
        gpu: &RenderResources,
        pipeline: &RenderPipeline,
        empty: &Group,
        sparse: &Group,
    ) {
        let q = gpu
            .0
            .wgpu_device()
            .create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 288,
            });
        let mut e = gpu.0.create_command_encoder(&default());
        let cases: &[&[(&RenderPipeline, &Group)]] =
            &[&[], &[(pipeline, empty)], &[(pipeline, sparse)]];
        for round in 0..48 {
            for offset in 0..3 {
                let i = round * 3 + (round + offset) % 3;
                self.draw(
                    &mut e,
                    Some(wgpu::RenderPassTimestampWrites {
                        query_set: &q,
                        beginning_of_pass_write_index: Some(i * 2),
                        end_of_pass_write_index: Some(i * 2 + 1),
                    }),
                    cases[i as usize % 3],
                );
            }
        }
        gpu.1.submit([e.finish()]);
        let ticks = clock::read_ticks(gpu, &q);
        for (i, name) in ["skip", "empty", "sparse"].into_iter().enumerate() {
            let mut times: Vec<_> = ticks
                .as_chunks::<6>()
                .0
                .iter()
                .skip(12)
                .map(|t| t[2 * i + 1] - t[2 * i])
                .collect();
            times.sort_unstable();
            let middle = times[17] + times[18];
            let ns = f64::from(u32::try_from(middle).unwrap())
                * 0.5
                * f64::from(gpu.1.get_timestamp_period());
            eprintln!("composition,{name},{ns} ns");
        }
    }
}
