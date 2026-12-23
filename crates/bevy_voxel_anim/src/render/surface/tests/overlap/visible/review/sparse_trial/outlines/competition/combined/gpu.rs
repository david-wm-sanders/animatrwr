//! Use the real four-sample target formats, OIT pane capture, ordering and
//! sticky failure flag. Small mixed fixtures fit in one hardware tile batch.
use super::*;
use bevy_msaa_oit::experimental::ResolveShader;
use wgpu as w;

pub(in super::super::super) fn pipeline(
    device: &w::Device,
    module: &w::ShaderModule,
    fmt: Option<w::TextureFormat>,
) -> w::RenderPipeline {
    let targets = [fmt.map(|format| w::ColorTargetState {
        format,
        blend: None,
        write_mask: w::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: Some("contour test"),
        layout: None,
        vertex: w::VertexState {
            module,
            entry_point: Some(if fmt.is_some() {
                "fullscreen"
            } else {
                "vertex"
            }),
            compilation_options: default(),
            buffers: &[],
        },
        fragment: Some(w::FragmentState {
            module,
            entry_point: Some(if fmt.is_some() {
                "composite"
            } else {
                "capture"
            }),
            compilation_options: default(),
            targets: if fmt.is_some() { &targets } else { &[] },
        }),
        primitive: default(),
        multisample: w::MultisampleState {
            count: 4,
            ..default()
        },
        depth_stencil: fmt.is_none().then_some(w::DepthStencilState {
            format: w::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(w::CompareFunction::Always),
            stencil: default(),
            bias: default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn texture(device: &w::Device, size: UVec2, format: w::TextureFormat, samples: u32) -> w::Texture {
    let usage = w::TextureUsages::RENDER_ATTACHMENT
        | if samples == 1 {
            w::TextureUsages::COPY_SRC
        } else {
            w::TextureUsages::TEXTURE_BINDING
        };
    device.create_texture(&w::TextureDescriptor {
        label: None,
        size: w::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: w::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
fn entry(binding: u32, resource: w::BindingResource<'_>) -> w::BindGroupEntry<'_> {
    w::BindGroupEntry { binding, resource }
}

struct Trial<'a> {
    dev: &'a RenderDevice,
    size: UVec2,
    shader: wgpu::ShaderModule,
    heads: Buffer,
    pool: Buffer,
    records: Buffer,
}

impl Trial<'_> {
    fn capture(&self, encoder: &mut CommandEncoder, plane: [f32; 2], overflow: bool) {
        let gpu = self.dev.wgpu_device();
        let pipe = pipeline(gpu, &self.shader, None);
        let depth =
            || texture(gpu, self.size, w::TextureFormat::Depth32Float, 4).create_view(&default());
        let opaque = depth();
        let dummy = depth();
        let attach = |view| w::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(w::Operations {
                load: w::LoadOp::Clear(0.),
                store: w::StoreOp::Store,
            }),
            stencil_ops: None,
        };
        drop(encoder.begin_render_pass(&w::RenderPassDescriptor {
            depth_stencil_attachment: Some(attach(&opaque)),
            ..default()
        }));
        let [z, slope] = plane;
        let triangle = [
            [-1., -1., z - slope, 1.],
            [3., -1., z + 3. * slope, 1.],
            [-1., 3., z - slope, 1.],
            [0., 1., 0., 0.5],
            [0.; 4],
        ];
        let vertices = self.dev.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&triangle),
            usage: BufferUsages::STORAGE,
        });
        let group = gpu.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                entry(0, vertices.as_entire_binding()),
                entry(1, w::BindingResource::TextureView(&opaque)),
                entry(2, self.heads.as_entire_binding()),
                entry(3, self.pool.as_entire_binding()),
            ],
        });
        let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
            depth_stencil_attachment: Some(attach(&dummy)),
            ..default()
        });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &group, &[]);
        for row in 0..self.size.y / 16 {
            let v = row * (self.size.x / 16) * 3;
            pass.set_scissor_rect(0, row * 16, self.size.x, 16);
            pass.draw(v..v + 3, 0..1);
            // Exhaust the spill pool in the last tile, after earlier tiles succeeded.
            if overflow && row == self.size.y / 16 - 1 {
                pass.set_scissor_rect(self.size.x - 16, row * 16, 16, 16);
                pass.draw(v..v + 3, 0..1);
            }
        }
    }

    fn draw(&self, world: &World, format: w::TextureFormat, bytes: u32) -> Vec<u8> {
        let gpu = self.dev.wgpu_device();
        let pipe = pipeline(gpu, &self.shader, Some(format));
        let group = gpu.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                entry(2, self.heads.as_entire_binding()),
                entry(3, self.pool.as_entire_binding()),
                entry(6, self.records.as_entire_binding()),
            ],
        });
        let mut encoder = gpu.create_command_encoder(&default());
        let view = texture(gpu, self.size, format, 4).create_view(&default());
        let output = texture(gpu, self.size, format, 1);
        let dst = output.create_view(&default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: Some(&dst),
                    depth_slice: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color::TRANSPARENT),
                        store: w::StoreOp::Discard,
                    },
                })],
                ..default()
            });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        let line = self.size.x * bytes;
        let pitch = line.next_multiple_of(256);
        let total = u64::from(pitch) * u64::from(self.size.y);
        let buffer = self.dev.create_buffer(&BufferDescriptor {
            label: None,
            size: total,
            usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            output.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: None,
                },
            },
            output.size(),
        );
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        read::<u8>(world, &buffer, total)
            .chunks_exact(pitch as usize)
            .flat_map(|r| r[..line as usize].iter().copied())
            .collect()
    }
}

pub(super) fn check(world: &World, size: UVec2, name: &str, rows: &[Hit], pane: Option<[f32; 2]>) {
    let dev = world.resource::<RenderDevice>();
    let validation = dev
        .wgpu_device()
        .push_error_scope(w::ErrorFilter::Validation);
    let shader = dev.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("ordered contours"),
        source: ShaderSource::Wgsl(ResolveShader::Mixed(include_str!("combined.wgsl")).source()),
    });
    // Header is 8-byte aligned, including the minimum heads array.
    let mut tile = vec![0u32; 258 + 2];
    let len = if pane.is_some() {
        size.x * size.y * 4
    } else {
        1
    };
    if pane.is_some() {
        assert_eq!(size, UVec2::new(64, 32));
        tile.resize(258 + len as usize, 0);
        tile[1] = len;
        for i in 0..8u32 {
            tile[2 + i as usize * 2] = i % 4 * 16;
            tile[3 + i as usize * 2] = i / 4 * 16;
        }
    }
    let storage = |contents| {
        dev.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        })
    };
    let trial = Trial {
        dev,
        size,
        shader,
        heads: storage(bytemuck::cast_slice(&tile)),
        pool: storage(&vec![0; len as usize * 32]),
        records: storage(bytemuck::cast_slice(rows)),
    };
    if let Some(plane) = pane {
        let mut encoder = dev.create_command_encoder(&default());
        trial.capture(&mut encoder, plane, name == "overflow");
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        assert_eq!(
            read::<u32>(world, &trial.heads, 4)[0],
            u32::from(name == "overflow")
        );
    }
    let hdr = trial.draw(world, w::TextureFormat::Rgba16Float, 8);
    let sdr = trial.draw(world, w::TextureFormat::Rgba8UnormSrgb, 4);
    if let Some(error) = bevy::tasks::block_on(validation.pop()) {
        panic!("{error}");
    }
    save(&format!("{name}.hdr"), &hdr);
    save(&format!("{name}.sdr"), &sdr);
    verify(size, name, rows, pane, &hdr, &sdr);
}

// Independent far-to-near reference. Reverse Z increases towards the eye.
// Use the standard 4x sample offsets for the subpixel pane crossing.
fn verify(size: UVec2, name: &str, rows: &[Hit], pane: Option<[f32; 2]>, hdr: &[u8], sdr: &[u8]) {
    let [_, owners, stride, _] = rows[0];
    let mut linear_error = 0f32;
    let mut encoded_error = 0f32;
    let mut partial = 0;
    let mut stack = Vec::with_capacity(4);
    for (p, bytes) in hdr.as_chunks::<8>().0.iter().enumerate() {
        let mut expected = Vec4::ZERO;
        for lane in 0..4 {
            let i = 1 + p * 4 + lane;
            let wall = rows[i][0];
            stack.clear();
            for k in 1..=owners {
                let [z, c, a, _] = rows[i + (k * stride) as usize];
                if z == 0 || z < wall {
                    continue;
                }
                let [red, green, blue, _] = c.to_le_bytes();
                stack.push((
                    z,
                    Vec3::new(f32::from(red), f32::from(green), f32::from(blue)) / 255.,
                    f32::from_bits(a),
                ));
            }
            if let Some([z, s]) = pane {
                let x = f32::from(u16::try_from(p % size.x as usize).unwrap())
                    + [0.375, 0.875, 0.125, 0.625][lane];
                stack.push(((z + s * (x / 32. - 1.)).to_bits(), Vec3::Y, 0.5));
            }
            stack.sort_by_key(|hit| hit.0);
            let mut dst = if wall == 0 { Vec4::ZERO } else { Vec4::W };
            for &(_, rgb, a) in &stack {
                dst = rgb.extend(1.) * a + dst * (1. - a);
            }
            if name != "overflow" {
                expected += 0.25 * dst;
            }
        }
        if expected.w > 0. && expected.w < 1. {
            partial += 1;
        }
        for (j, v) in expected.to_array().into_iter().enumerate() {
            let value = half::f16::from_le_bytes([bytes[j * 2], bytes[j * 2 + 1]]).to_f32();
            assert!(value.is_finite());
            linear_error = linear_error.max((value - v).abs());
            let mut byte = f32::from(sdr[p * 4 + j]) / 255.;
            if j != 3 {
                byte = if byte <= 0.04045 {
                    byte / 12.92
                } else {
                    ((byte + 0.055) / 1.055).powf(2.4)
                };
            }
            encoded_error = encoded_error.max((byte - v).abs());
            if expected == Vec4::ZERO {
                assert_eq!((byte, value), (0., 0.));
            }
        }
    }
    eprintln!("verify,{name},{linear_error},{encoded_error},{partial}");
    assert!(
        linear_error <= 0.0015 && encoded_error <= 0.012,
        "{name}: {linear_error} / {encoded_error}"
    );
}
