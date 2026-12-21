//! Compare fixed-function and shader blending over the same opaque samples.
//! The Bevy cameras have render-only MSAA colour. Private copies let us
//! inspect samples before resolve without modifying Bevy.
use super::super::{crossing, scene_depth};
use super::*;

const SRGB: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const PIXELS: u64 = SIZE as u64 * SIZE as u64;
const COLOR_BYTES: u64 = PIXELS * 4 * size_of::<Colors>() as u64;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Colors {
    background: [f32; 4],
    native: [f32; 4],
    explicit: [f32; 4],
}

struct Probe {
    trial: Trial,
    pipelines: Pipelines,
    background: TextureView,
    native: TextureView,
    blended: TextureView,
    images: [Texture; 3],
    samples: Buffer,
    staging: Buffer,
}

struct Pipelines {
    paint: RenderPipeline,
    explicit: RenderPipeline,
    linear: RenderPipeline,
    inspect: ComputePipeline,
}

pub(crate) fn explicit_pipeline(device: &RenderDevice, format: TextureFormat) -> RenderPipeline {
    Pipelines::new(device, format).explicit
}

impl Pipelines {
    fn new(device: &RenderDevice, format: TextureFormat) -> Self {
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("sampleable opaque scene"),
            source: ShaderSource::Wgsl(
                concat!(
                    include_str!("../compute.wgsl"),
                    "\n",
                    include_str!("background.wgsl")
                )
                .into(),
            ),
        });
        let render =
            |vertex, fragment, count, targets: &[Option<ColorTargetState>], depth_stencil| {
                device.create_render_pipeline(&RawRenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: None,
                    vertex: RawVertexState {
                        module: &shader,
                        entry_point: Some(vertex),
                        compilation_options: default(),
                        buffers: &[],
                    },
                    fragment: Some(RawFragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        compilation_options: default(),
                        targets,
                    }),
                    multisample: MultisampleState { count, ..default() },
                    primitive: default(),
                    depth_stencil,
                    multiview_mask: None,
                    cache: None,
                })
            };
        let colors = [(); 4].map(|()| {
            Some(ColorTargetState {
                format,
                blend: None,
                write_mask: default(),
            })
        });
        let depth = DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: default(),
            bias: default(),
        };

        Self {
            paint: render("obstacle", "paint", 4, &colors, Some(depth)),
            explicit: render("triangle", "explicit_blend", 4, &colors[..1], None),
            linear: render("triangle", "linear_resolve", 1, &colors[..1], None),
            inspect: device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some("inspect stored samples"),
                layout: None,
                module: &shader,
                entry_point: Some("inspect"),
                compilation_options: default(),
                cache: None,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Case {
    opacity: [f32; 2],
    obstacles: bool,
    explicit_first: bool,
    swap_cameras: bool,
}

impl Probe {
    fn new(device: &RenderDevice) -> Self {
        let texture = |sample_count, usage| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: TextureDimension::D2,
                format: SRGB,
                usage: TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            })
        };
        let msaa = || texture(4, TextureUsages::TEXTURE_BINDING).create_view(&default());
        let buffer = |size, usage| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            trial: Trial::build(device, Some(UVec2::splat(SIZE)), SRGB),
            pipelines: Pipelines::new(device, SRGB),
            background: msaa(),
            native: msaa(),
            blended: msaa(),
            images: [(); 3].map(|()| texture(1, TextureUsages::COPY_SRC)),
            samples: buffer(COLOR_BYTES, BufferUsages::COPY_SRC | BufferUsages::STORAGE),
            staging: buffer(
                COLOR_BYTES + MAX_LANE_BYTES + 5 * MAX_IMAGE_BYTES,
                BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            ),
        }
    }

    fn draw(&self, pair: &Pair, frame: &mut Frame, case: Case) -> Counts {
        let world = pair.app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let views = pair
            .cameras
            .map(|c| pair.app.world().get::<RenderEntity>(c).unwrap().id());
        let camera = views.map(|id| world.get::<ViewTarget>(id).unwrap());
        let native = usize::from(case.swap_cameras);
        let explicit = 1 - native;
        let depth = world
            .get::<ViewDepthStencilTexture>(views[0])
            .unwrap()
            .texture()
            .create_view(&default());
        let mut encoder = device.create_command_encoder(&default());
        let targets = self.images.each_ref().map(|t| t.create_view(&default()));
        self.paint_scene(&mut encoder, camera, &depth, &targets[0], case.obstacles);
        let green = Some(LinearRgba::GREEN);
        let group = self.trial.bind(
            world,
            views,
            &depth,
            case.opacity.map(SurfaceFade::Uniform),
            None,
        );
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.trial.compose);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(SIZE / 8, SIZE / 8, 1);
        }
        for shader in [case.explicit_first, !case.explicit_first] {
            if shader {
                self.composite(
                    device,
                    &mut encoder,
                    &self.pipelines.explicit,
                    camera[explicit].get_color_attachment(),
                    4,
                );
                self.composite(
                    device,
                    &mut encoder,
                    &self.pipelines.explicit,
                    attachment(&self.blended, Some(&targets[1]), green),
                    4,
                );
            } else {
                self.trial.blend(world, views[native], &mut encoder);
                let group = device.create_bind_group(
                    "native copy",
                    &self.trial.blend.get_bind_group_layout(0).into(),
                    &BindGroupEntries::with_indices((
                        (0, self.trial.output.as_entire_binding()),
                        (4, &depth),
                    )),
                );
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &[Some(attachment(&self.native, Some(&targets[0]), None))],
                    ..default()
                });
                pass.set_pipeline(&self.trial.blend);
                pass.set_bind_group(0, &*group, &[]);
                pass.draw(0..3, 0..4);
            }
        }
        self.composite(
            device,
            &mut encoder,
            &self.pipelines.linear,
            attachment(&targets[2], None, green),
            1,
        );
        self.readback(world, encoder, [camera[native], camera[explicit]]);
        if case.obstacles {
            frame.wall = scene_depth(&pair.app, pair.cameras[0]);
        }
        let data = self.staging.slice(..).get_mapped_range().unwrap();
        let result = check(frame, pair.model(), case.opacity, &data);
        assert_eq!(result.depth_edges > 0, case.obstacles);
        drop(data);
        self.staging.unmap();
        result
    }

    fn paint_scene(
        &self,
        encoder: &mut CommandEncoder,
        camera: [&ViewTarget; 2],
        depth: &TextureView,
        target: &TextureView,
        obstacles: bool,
    ) {
        // The cameras already contain the green wall. Leave both untouched
        // in the control case. For the other case one raster seeds all four
        // attachments. Both blends use the same overlay and camera A depth.
        let green = Some(LinearRgba::GREEN);
        let copies = [
            Some(attachment(&self.background, None, green)),
            Some(attachment(&self.native, Some(target), green)),
        ];
        if !obstacles {
            drop(encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &copies,
                ..default()
            }));
            return;
        }
        let [background, native] = copies;
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[
                Some(camera[0].get_color_attachment()),
                Some(camera[1].get_color_attachment()),
                background,
                native,
            ],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        pass.set_pipeline(&self.pipelines.paint);
        pass.draw(0..6, 0..1);
    }

    fn composite(
        &self,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        target: RenderPassColorAttachment,
        instances: u32,
    ) {
        let group = device.create_bind_group(
            "over opaque samples",
            &pipeline.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                self.trial.output.as_entire_binding(),
                &self.background,
            )),
        );
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(target)],
            ..default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.draw(0..3, 0..instances);
    }

    fn readback(&self, world: &World, mut encoder: CommandEncoder, camera: [&ViewTarget; 2]) {
        let device = world.resource::<RenderDevice>();
        let group = device.create_bind_group(
            "stored colours",
            &self.pipelines.inspect.get_bind_group_layout(0).into(),
            &BindGroupEntries::with_indices((
                (1, &self.background),
                (2, &self.native),
                (3, &self.blended),
                (5, self.samples.as_entire_binding()),
            )),
        );
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.pipelines.inspect);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(SIZE / 8, SIZE / 8, 1);
        }
        encoder.copy_buffer_to_buffer(&self.samples, 0, &self.staging, 0, COLOR_BYTES);
        encoder.copy_buffer_to_buffer(
            &self.trial.output,
            0,
            &self.staging,
            COLOR_BYTES,
            MAX_LANE_BYTES,
        );
        for (i, image) in self
            .images
            .iter()
            .chain(camera.map(ViewTarget::main_texture))
            .enumerate()
        {
            encoder.copy_texture_to_buffer(
                image.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &self.staging,
                    layout: TexelCopyBufferLayout {
                        offset: COLOR_BYTES + MAX_LANE_BYTES + i as u64 * MAX_IMAGE_BYTES,
                        bytes_per_row: Some(SIZE * 4),
                        rows_per_image: None,
                    },
                },
                image.size(),
            );
        }
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        self.staging
            .slice(..)
            .map_async(MapMode::Read, |r| r.unwrap());
        device.poll(gpu_benchmark::readback_wait()).unwrap();
    }
}

fn attachment<'a>(
    view: &'a TextureView,
    resolve_target: Option<&'a TextureView>,
    clear: Option<LinearRgba>,
) -> RenderPassColorAttachment<'a> {
    RenderPassColorAttachment {
        view,
        resolve_target: resolve_target.map(std::ops::Deref::deref),
        depth_slice: None,
        ops: Operations {
            load: clear.map_or(LoadOp::Load, |c| LoadOp::Clear(c.into())),
            store: StoreOp::Store,
        },
    }
}

// Count each affected sample or resolved pixel once across all channels.
#[derive(Default, Debug)]
struct Counts {
    depth_edges: usize,
    early_resolve_errors: usize,
    stored: [usize; 2],
    resolved: [usize; 5],
}

fn bytes(rgb: Vec3) -> [u8; 4] {
    Srgba::from(LinearRgba::new(rgb.x, rgb.y, rgb.z, 1.)).to_u8_array()
}

fn differs(left: [u8; 4], right: [u8; 4]) -> bool {
    left.into_iter().zip(right).any(|(a, b)| a.abs_diff(b) > 2)
}

fn wall(depth: f32) -> Vec3 {
    if (depth - 0.1 / 17.).abs() < 1e-7 {
        Vec3::Y
    } else if (depth - 0.1 / 12.).abs() < 1e-7 {
        Vec3::new(0., 0.21586, 1.)
    } else {
        assert!((depth - 0.1 / 7.).abs() < 1e-7);
        Vec3::new(1., 1., 0.)
    }
}

fn check(frame: &Frame, model: &VoxelModelAsset, opacity: [f32; 2], data: &[u8]) -> Counts {
    let (samples, rest) = data.split_at(usize::try_from(COLOR_BYTES).unwrap());
    let (overlay, images) = rest.split_at(usize::try_from(MAX_LANE_BYTES).unwrap());
    let colors: &[[Colors; 4]] = bytemuck::cast_slice(samples);
    let lanes: &[[Lane; 4]] = bytemuck::cast_slice(overlay);
    let images: &[[u8; 4]] = bytemuck::cast_slice(images);
    let mut counts = Counts::default();
    for (p, pixel) in colors.iter().enumerate() {
        let reference = frame.pixel(model, p, opacity);
        let mut rgb = Vec3::ZERO;
        // Negative control. Even a perfect linear resolve of the wall loses
        // which colour went with each depth at an occluder edge.
        let mean_wall = frame.wall[p].map(wall).into_iter().sum::<Vec3>() * 0.25;
        let mut early = Vec3::ZERO;
        let mut overlaps = false;
        for (i, sample) in pixel.iter().enumerate() {
            let lane = lanes[p][i];
            let z = frame.wall[p][i];
            let background = wall(z);
            assert!(Vec4::from_array(sample.background).abs_diff_eq(background.extend(1.), 0.002));
            let mut through = 1.;
            for (j, layer) in frame.layers.iter().enumerate() {
                let winner = layer[p][i];
                assert_eq!(lane.owners[j], winner.owner);
                assert_eq!(lane.depths[j].to_bits(), winner.depth.to_bits());
                if winner.owner != 0 {
                    overlaps = true;
                    if winner.depth >= z {
                        through *= 1. - opacity[j];
                    }
                }
            }
            // The bundled arm uses opaque point and outline colours. Remove
            // the reference's green wall and substitute the actual sample.
            let overlay = reference[i] - through * Vec3::Y;
            assert!(Vec4::from_array(lane.overlay).abs_diff_eq(overlay.extend(1. - through), 1e-5));
            let expected = overlay + through * background;
            rgb += expected * 0.25;
            early += (overlay + through * mean_wall) * 0.25;
            for (j, stored) in [sample.native, sample.explicit].into_iter().enumerate() {
                assert!((stored[3] - 1.).abs() < 1e-5);
                counts.stored[j] += usize::from(differs(
                    bytes(Vec4::from_array(stored).truncate()),
                    bytes(expected),
                ));
            }
        }
        counts.early_resolve_errors += usize::from(differs(bytes(early), bytes(rgb)));
        if overlaps
            && frame.wall[p]
                .iter()
                .any(|z| (*z - frame.wall[p][0]).abs() > 1e-7)
        {
            counts.depth_edges += 1;
        }
        for (j, count) in counts.resolved.iter_mut().enumerate() {
            let got = images[j * colors.len() + p];
            if differs(got, bytes(rgb)) {
                if *count == 0 {
                    eprintln!("path {j} pixel {p}: {got:?} vs {:?}", bytes(rgb));
                }
                *count += 1;
            }
        }
    }
    counts
}

#[test]
#[ignore = "requires a graphics adapter with 4x MSAA"]
fn compare_scene_composition() {
    let mut pair = Pair::arms(0., |_| {});
    let probe = Probe::new(pair.app.sub_app(RenderApp).world().resource());
    let mut failed = [[0; 5]; 2];
    for repeat in 0..4 {
        for obstacles in [false, true] {
            for opacity in [[0.5, 0.5], [0.25, 0.75], [0., 0.], [1., 1.]] {
                let case = Case {
                    opacity,
                    obstacles,
                    explicit_first: repeat % 2 != 0,
                    swap_cameras: repeat >= 2,
                };
                let mut frame = pair.frame(crossing(), 12., -5.);
                let counts = probe.draw(&pair, &mut frame, case);
                if repeat == 0 || counts.resolved != [0; 5] || counts.stored != [0; 2] {
                    eprintln!("{case:?} {counts:?}");
                }
                assert_eq!(counts.stored, [0; 2]);
                assert_eq!(
                    counts.early_resolve_errors > 0,
                    obstacles && opacity != [0., 0.]
                );
                for (n, mismatches) in failed[usize::from(obstacles)]
                    .iter_mut()
                    .zip(counts.resolved)
                {
                    *n += usize::from(mismatches > 0);
                }
            }
        }
    }
    eprintln!(
        "Failed frames (wall, obstacles) of 16 [private native, private shader, linear resolve, camera native, camera shader]: {failed:?}"
    );
    assert_eq!(failed, [[0; 5]; 2]);
}
