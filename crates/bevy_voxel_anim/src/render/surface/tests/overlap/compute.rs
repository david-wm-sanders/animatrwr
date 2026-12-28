//! Test-only two-surface compute pass. Leave the normal camera paths untouched.
mod background;
pub(super) use background::explicit_pipeline;

use super::{
    Frame, Pair, SIZE,
    atlas::{Atlas, Region},
    composite, headless, owners,
};
use crate::{
    SurfaceFade,
    components::SkeletonData,
    point_buffer::pack_color,
    render::{
        BillboardBuffers,
        characters::CharacterTable,
        skinning::SkinningScratch,
        surface::{SurfaceRequest, Surfaces, composite::parameters},
    },
};
use bevy::{
    prelude::*,
    render::{
        RenderApp,
        render_asset::RenderAssets,
        render_resource::*,
        renderer::{RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
        sync_world::RenderEntity,
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};
use bevy_rwr_assets::{VoxelModelAsset, parse_animation_asset, parse_voxel_model};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Lane {
    pub owners: [u32; 2],
    depths: [f32; 2],
    pub overlay: [f32; 4],
}

pub(super) struct Trial {
    compose: ComputePipeline,
    blend: RenderPipeline,
    masked: Option<RenderPipeline>,
    pub output: Buffer,
    staging: Option<Buffer>,
}

#[derive(Clone, Copy)]
enum Storage {
    Dense,
    Atlas,
    ForceOverflow,
}

// Keep the pre-blend samples and native resolved bytes separate. Two MSAA
// resolves can differ even when the atlas produced identical shader inputs.
struct Comparison {
    samples: Vec<u8>,
    raw: Vec<u8>,
    rgba: Vec<u8>,
}

impl Comparison {
    fn compare(&self, other: &Self, case: Option<&str>) {
        assert_eq!(self.samples.len(), other.samples.len());
        assert_eq!(self.raw.len(), other.raw.len());
        assert_eq!(self.rgba.len(), other.rgba.len());
        let first = self
            .samples
            .iter()
            .zip(&other.samples)
            .position(|(a, b)| a != b);
        assert_eq!(first, None, "{case:?} first changed byte in linear samples");
        let changes = self
            .rgba
            .iter()
            .zip(&other.rgba)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| (i, a.abs_diff(*b)))
            .collect::<Vec<_>>();
        if let Some(&(i, _)) = changes.first() {
            let channel = |image: &Self| {
                if image.raw.len() == image.rgba.len() {
                    f32::from(image.raw[i])
                } else {
                    half::f16::from_le_bytes([image.raw[i * 2], image.raw[i * 2 + 1]]).to_f32()
                }
            };
            panic!(
                "{case:?} identical linear samples, {} changed bytes, max delta {}, first byte {i}: {} vs {}, raw {} vs {}",
                changes.len(),
                changes.iter().map(|t| t.1).max().unwrap(),
                self.rgba[i],
                other.rgba[i],
                channel(self),
                channel(other)
            );
        }
    }
}

const MAX_IMAGE_BYTES: u64 = SIZE as u64 * SIZE as u64 * 4;
const MAX_LANE_BYTES: u64 = MAX_IMAGE_BYTES * size_of::<Lane>() as u64;

// The full-precision layouts end with a vec4 of premultiplied linear colour.
// Packed uses separate shader entry points with a single pair of u32s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum OutputLayout {
    Audit,
    Padded,
    Compact,
    Packed,
}

impl OutputLayout {
    pub fn full_precision_vectors(self) -> u32 {
        match self {
            Self::Audit | Self::Padded => 2,
            Self::Compact | Self::Packed => 1,
        }
    }

    pub fn bytes(self, size: UVec2, limits: &WgpuLimits) -> Option<u64> {
        let stride = if self == Self::Packed {
            size_of::<[u32; 2]>() as u64
        } else {
            u64::from(self.full_precision_vectors()) * size_of::<[f32; 4]>() as u64
        };
        // The shader indexes vectors with u32 even on devices with larger buffers.
        let samples = size.x.checked_mul(size.y)?.checked_mul(4)?;
        samples.checked_mul(self.full_precision_vectors())?;
        let bytes = u64::from(samples) * stride;
        (bytes > 0
            && bytes
                <= limits
                    .max_buffer_size
                    .min(limits.max_storage_buffer_binding_size))
        .then_some(bytes)
    }
}

impl Trial {
    fn new(pair: &Pair) -> Self {
        let view = pair
            .app
            .world()
            .get::<RenderEntity>(pair.cameras[0])
            .unwrap()
            .id();
        Self::for_view(pair.app.sub_app(RenderApp).world(), view)
    }

    pub fn for_view(world: &World, view: Entity) -> Self {
        let format = world.get::<ViewTarget>(view).unwrap().main_texture_format();
        eprintln!("Overlap camera format {format:?}");
        Self::build(world.resource(), None, format)
    }

    // Timed views never allocate or map a diagnostic readback.
    pub fn build(device: &RenderDevice, timed: Option<UVec2>, format: TextureFormat) -> Self {
        Self::with_output(device, timed, format, OutputLayout::Audit)
    }

    pub fn with_output(
        device: &RenderDevice,
        timed: Option<UVec2>,
        format: TextureFormat,
        layout: OutputLayout,
    ) -> Self {
        let size = timed.unwrap_or(UVec2::splat(SIZE));
        let bytes = layout
            .bytes(size, &device.limits())
            .expect("surface output exceeds device limits");
        if timed.is_none() {
            assert_eq!(layout, OutputLayout::Audit);
        }
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("two independent surfaces"),
            source: ShaderSource::Wgsl(include_str!("compute.wgsl").into()),
        });
        let compose = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some("compose surface winners"),
            layout: None,
            module: &shader,
            entry_point: Some("compose"),
            compilation_options: default(),
            cache: None,
        });
        let blend_pipeline = |entry| {
            device.create_render_pipeline(&RawRenderPipelineDescriptor {
                label: Some("blend surface samples"),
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
                    compilation_options: PipelineCompilationOptions {
                        constants: &[(
                            "VECTORS_PER_SAMPLE",
                            f64::from(layout.full_precision_vectors()),
                        )],
                        ..default()
                    },
                    targets: &[Some(ColorTargetState {
                        format,
                        blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: default(),
                    })],
                }),
                multisample: MultisampleState {
                    count: 4,
                    ..default()
                },
                primitive: default(),
                depth_stencil: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let allocate = |size, usage| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            compose,
            blend: blend_pipeline(if layout == OutputLayout::Packed {
                "blend_packed"
            } else {
                "blend"
            }),
            masked: (layout == OutputLayout::Packed).then(|| blend_pipeline("blend_masked")),
            // Test captures can seed skipped pixels to detect stale reads.
            output: allocate(
                bytes,
                BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            ),
            staging: timed.is_none().then(|| {
                allocate(
                    MAX_LANE_BYTES + MAX_IMAGE_BYTES * u64::from(pixel_bytes(format) / 4),
                    BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                )
            }),
        }
    }

    fn bind(
        &self,
        world: &World,
        views: [Entity; 2],
        depth: &TextureView,
        fades: [SurfaceFade; 2],
        atlas: Option<&Atlas>,
    ) -> BindGroup {
        let device = world.resource::<RenderDevice>();
        let [a, b] = views.map(|v| &world.resource::<Surfaces>().views[&v]);
        let (centres, ranges) = world.resource::<SkinningScratch>().posed_centres().unwrap();
        let table = world.resource::<CharacterTable>();
        let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
        let inputs = [a, b].map(|surface| {
            let draw = surface.ready.first().unwrap().draw;
            let buffers = world.get::<BillboardBuffers>(draw).unwrap();
            let (slot, row, _) = table.ready_row(draw).unwrap();
            let page = &pages.get(buffers.points.id()).unwrap().buffer;
            (draw, page, row, ranges[slot as usize].start)
        });
        let words = [0, 1].map(|i| {
            let (draw, _, row, start) = inputs[i];
            parameters(row, &SurfaceRequest::new(draw, fades[i]).unwrap(), start)
        });
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&words),
            usage: BufferUsages::UNIFORM,
        });
        let screen = URect::new(0, 0, a.owner.texture.width(), a.owner.texture.height());
        let (sources, regions) = match atlas {
            Some(atlas) => ([&atlas.pair; 2], atlas.regions),
            None => (
                [a, b],
                [Region {
                    screen,
                    origin: UVec2::ZERO,
                }; 2],
            ),
        };
        let layout = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("screen rectangles and atlas origins"),
            contents: bytemuck::bytes_of(&regions.map(Region::words)),
            usage: BufferUsages::UNIFORM,
        });
        device.create_bind_group(
            "two winning surfaces",
            &self.compose.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                &sources[0].owner.default_view,
                &sources[0].depth.default_view,
                &sources[1].owner.default_view,
                &sources[1].depth.default_view,
                depth,
                inputs[0].1.as_entire_binding(),
                inputs[1].1.as_entire_binding(),
                centres.as_entire_binding(),
                params.as_entire_binding(),
                self.output.as_entire_binding(),
                layout.as_entire_binding(),
            )),
        )
    }

    fn run(&self, pair: &Pair, frame: &Frame, fades: [SurfaceFade; 2], capture: Option<&str>) {
        // The two synchronised colour targets contain the same wall. Run
        // the dense and packed paths once each without re-rendering the pose.
        let dense = self.render(pair, frame, fades, Storage::Dense);
        let packed = self.render(pair, frame, fades, Storage::Atlas);
        dense.compare(&packed, capture);
        if let (Some(name), Some(root)) = (capture, std::env::var_os("RWR_SURFACE_OUTPUT")) {
            use std::{fs, io::Write, path::PathBuf};
            let backend = pair
                .app
                .sub_app(RenderApp)
                .world()
                .resource::<bevy::render::renderer::RenderAdapterInfo>()
                .backend;
            let dir = PathBuf::from(root)
                .join(format!("{backend:?}"))
                .join("overlap");
            fs::create_dir_all(&dir).unwrap();
            fs::File::create_new(dir.join(format!("{name}.rgba")))
                .unwrap()
                .write_all(&packed.rgba)
                .unwrap();
        }
    }

    fn render(
        &self,
        pair: &Pair,
        frame: &Frame,
        fades: [SurfaceFade; 2],
        storage: Storage,
    ) -> Comparison {
        let world = pair.app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let views = pair
            .cameras
            .map(|c| pair.app.world().get::<RenderEntity>(c).unwrap().id());
        let scene = views[usize::from(!matches!(storage, Storage::Dense))];
        let target = world.get::<ViewTarget>(scene).unwrap();
        let size = target.main_texture().size();
        assert!(size.width <= SIZE && size.height <= SIZE && size.width.is_multiple_of(64));
        let depth = world
            .get::<ViewDepthStencilTexture>(scene)
            .unwrap()
            .texture()
            .create_view(&default());
        let mut encoder = device.create_command_encoder(&default());
        let atlas = match storage {
            Storage::Dense => None,
            Storage::Atlas => Some(
                Atlas::draw(pair, views, &mut encoder, 2 * SIZE).expect("both full viewports fit"),
            ),
            Storage::ForceOverflow => {
                let result = Atlas::draw(pair, views, &mut encoder, 1);
                assert!(
                    result.is_none(),
                    "overfull page must use both original pairs"
                );
                result
            }
        };
        if let Some(atlas) = &atlas {
            atlas.report(frame);
        }
        let group = self.bind(world, views, &depth, fades, atlas.as_ref());
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.compose);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
        }
        self.finish(world, scene, encoder, |lanes, image, raw| {
            verify(pair, frame, fades, lanes, image);
            Comparison {
                samples: bytemuck::cast_slice(lanes).to_vec(),
                raw: raw.to_vec(),
                rgba: bytemuck::cast_slice(image).to_vec(),
            }
        })
    }

    pub fn blend(&self, world: &World, scene: Entity, encoder: &mut CommandEncoder) {
        self.blend_region(world, scene, encoder, None, false, None);
    }

    pub fn blend_region(
        &self,
        world: &World,
        scene: Entity,
        encoder: &mut CommandEncoder,
        scissor: Option<URect>,
        defer_resolve: bool,
        directory: Option<&Buffer>,
    ) {
        let device = world.resource::<RenderDevice>();
        let target = world.get::<ViewTarget>(scene).unwrap();
        let depth = world
            .get::<ViewDepthStencilTexture>(scene)
            .unwrap()
            .texture()
            .create_view(&default());
        let mut entries = DynamicBindGroupEntries::new_with_indices((
            (0, self.output.as_entire_binding()),
            (4, &depth),
        ));
        let pipeline = if let Some(bins) = directory {
            entries = entries.extend_with_indices(((11, bins.as_entire_binding()),));
            self.masked
                .as_ref()
                .expect("masked blend requires packed output")
        } else {
            &self.blend
        };
        let group = device.create_bind_group(
            "surface overlays",
            &pipeline.get_bind_group_layout(0).into(),
            &entries,
        );
        {
            let mut attachment = target.get_color_attachment();
            if defer_resolve {
                attachment.resolve_target = None;
            }
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(attachment)],
                ..default()
            });
            if let Some(rect) = scissor {
                pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
            }
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &*group, &[]);
            pass.draw(0..3, 0..4);
        }
    }

    pub fn finish<T>(
        &self,
        world: &World,
        scene: Entity,
        mut encoder: CommandEncoder,
        check: impl FnOnce(&[[Lane; 4]], &[[u8; 4]], &[u8]) -> T,
    ) -> T {
        self.blend(world, scene, &mut encoder);
        let device = world.resource::<RenderDevice>();
        let target = world.get::<ViewTarget>(scene).unwrap();
        let size = target.main_texture().size();
        let format = target.main_texture_format();
        let pitch = size.width * pixel_bytes(format);
        let image_bytes = u64::from(pitch) * u64::from(size.height);
        let lane_bytes =
            u64::from(size.width) * u64::from(size.height) * 4 * size_of::<Lane>() as u64;
        let staging = self.staging.as_ref().unwrap();
        encoder.copy_buffer_to_buffer(&self.output, 0, staging, 0, lane_bytes);
        encoder.copy_texture_to_buffer(
            target.main_texture().as_image_copy(),
            TexelCopyBufferInfo {
                buffer: staging,
                layout: TexelCopyBufferLayout {
                    offset: lane_bytes,
                    bytes_per_row: Some(pitch),
                    rows_per_image: None,
                },
            },
            target.main_texture().size(),
        );
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
        device.poll(gpu_benchmark::readback_wait()).unwrap();
        let result = {
            let data = staging.slice(..).get_mapped_range().unwrap();
            let (lanes, image) = data[..usize::try_from(lane_bytes + image_bytes).unwrap()]
                .split_at(usize::try_from(lane_bytes).unwrap());
            let rgba = resolved_srgba(image, format);
            check(
                bytemuck::cast_slice(lanes),
                bytemuck::cast_slice(&rgba),
                image,
            )
        };
        staging.unmap();
        result
    }
}

fn pixel_bytes(format: TextureFormat) -> u32 {
    match format {
        TextureFormat::Rgba8UnormSrgb => 4,
        TextureFormat::Rgba16Float => 8,
        _ => panic!("unexpected camera colour format {format:?}"),
    }
}

// Match the byte-based reference only after hardware has resolved all samples.
pub(super) fn resolved_srgba(image: &[u8], format: TextureFormat) -> std::borrow::Cow<'_, [u8]> {
    if pixel_bytes(format) == 4 {
        return image.into();
    }
    let (pixels, remainder) = image.as_chunks::<8>();
    assert!(remainder.is_empty(), "incomplete RGBA16F pixel");
    pixels
        .iter()
        .flat_map(|pixel| {
            let channels = std::array::from_fn(|i| {
                half::f16::from_le_bytes([pixel[2 * i], pixel[2 * i + 1]]).to_f32()
            });
            Srgba::from(LinearRgba::from_f32_array(channels)).to_u8_array()
        })
        .collect::<Vec<_>>()
        .into()
}

// Calculate colour once per model point on the CPU. Reconstruct sweep
// weights from the host parameters and skin matrices, independently of WGSL.
pub(super) fn palette(
    world: &World,
    model: &VoxelModelAsset,
    actor: Entity,
    fade: SurfaceFade,
) -> Vec<[Vec4; 2]> {
    let skeleton = world.get::<SkeletonData>(actor).unwrap();
    let draw = world.get::<Children>(actor).unwrap()[0];
    let outline = world
        .get::<crate::SkinnedUniforms>(draw)
        .unwrap()
        .outline_color;
    let unpack = |v| Vec4::from_array(pack_color(v).to_le_bytes().map(|b| f32::from(b) / 255.));
    let outline = unpack(outline.to_array());
    model
        .points
        .iter()
        .map(|p| {
            let mut colour = unpack(p.color.to_f32_array());
            colour.w *= match fade {
                SurfaceFade::Uniform(alpha) => alpha,
                SurfaceFade::Sweep {
                    progress,
                    bottom,
                    top,
                    width,
                    padding,
                } => {
                    let y = skeleton.skin_matrices[p.bone_index as usize]
                        .transform_point3(p.position.as_vec3())
                        .y;
                    let edge = bottom - padding + progress * (top - bottom + 2. * padding + width);
                    let t = ((edge - y) / width).clamp(0., 1.);
                    t * t * (3. - 2. * t)
                }
            };
            [colour, outline.with_w(outline.w * colour.w)]
        })
        .collect()
}

fn verify(
    pair: &Pair,
    frame: &Frame,
    fades: [SurfaceFade; 2],
    lanes: &[[Lane; 4]],
    image: &[[u8; 4]],
) {
    let world = pair.app.world();
    let models = world.resource::<Assets<VoxelModelAsset>>();
    let palettes = [0, 1].map(|i| {
        palette(
            world,
            models.get(&pair.models[i]).unwrap(),
            pair.actors[i],
            fades[i],
        )
    });
    assert_eq!(lanes.len(), frame.wall.len());
    assert_eq!(image.len(), lanes.len());
    let mut max_error = 0f32;
    let mut max_byte = 0;
    let mut rounded = 0;
    for (i, pixel) in lanes.iter().enumerate() {
        let mut resolved = Vec3::ZERO;
        let mut rounded_green = 0.;
        for (lane, gpu) in pixel.iter().enumerate() {
            let wall = frame.wall[i][lane];
            let mut transmission = 1.;
            let winners = std::array::from_fn(|instance| {
                let s = frame.layers[instance][i][lane];
                assert_eq!(
                    gpu.owners[instance], s.owner,
                    "pixel {i}, lane {lane}, actor {instance}"
                );
                assert_eq!(
                    gpu.depths[instance].to_bits(),
                    s.depth.to_bits(),
                    "pixel {i}, lane {lane}, actor {instance}"
                );
                let rgba = s.owner.checked_sub(1).map_or(Vec4::ZERO, |id| {
                    palettes[instance][(id >> 1) as usize][(id & 1) as usize]
                });
                if s.depth >= wall {
                    transmission *= 1. - rgba.w;
                }
                (s, rgba)
            });
            let rgb = composite(winners, wall);
            resolved += rgb * 0.25;
            // Only the green wall contributes destination colour. Model
            // a blend unit rounding its destination factor to UNORM8 before
            // sRGB conversion. Keep the linear test independent of this.
            rounded_green += (rgb.y - transmission + (transmission * 255.).round() / 255.) * 0.25;
            let expected = (rgb - transmission * Vec3::Y).extend(1. - transmission);
            let actual = Vec4::from_array(gpu.overlay);
            assert!(
                actual.is_finite() && actual.abs_diff_eq(expected, 1e-5),
                "pixel {i}, lane {lane}: {actual:?} vs {expected:?}"
            );
            max_error = max_error.max((actual - expected).abs().max_element());
        }
        let expected =
            Srgba::from(LinearRgba::new(resolved.x, resolved.y, resolved.z, 1.)).to_u8_array();
        for (channel, (a, b)) in image[i].into_iter().zip(expected).enumerate() {
            max_byte = max_byte.max(a.abs_diff(b));
            if channel == 1 && a.abs_diff(b) > 2 {
                let quantised =
                    Srgba::from(LinearRgba::new(0., rounded_green, 0., 1.)).to_u8_array()[1];
                assert!(
                    a.abs_diff(quantised) <= 1,
                    "pixel {i}: green {a} vs {b}, rounded factor predicts {quantised}"
                );
                rounded += 1;
                continue;
            }
            assert!(
                a.abs_diff(b) <= 2,
                "pixel {i}: {:?} vs {expected:?}, linear {resolved:?}, lanes {:?}",
                image[i],
                pixel.map(|s| s.overlay)
            );
        }
    }
    eprintln!(
        "{} samples, max linear delta {max_error:.8}, max sRGB byte delta {max_byte}, rounded green checks {rounded}",
        lanes.len() * 4
    );
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn compute_matches_independent_samples() {
    let mut pair = Pair::arms(0., |model| {
        // Transparent front point over an opaque interior and a partially
        // transparent neighbour. Neither changes which surface wins.
        for point in &mut model.points {
            match point.position.as_ivec3().to_array() {
                [0, 1, 1] => point.color.alpha = 0.,
                [1, 1, 1] => point.color.alpha = 0.6,
                _ => {}
            }
        }
    });
    let draw = pair.app.world().get::<Children>(pair.actors[1]).unwrap()[0];
    pair.app
        .world_mut()
        .get_mut::<crate::SkinnedUniforms>(draw)
        .unwrap()
        .outline_color = Vec4::new(1., 0., 1., 0.5);
    let trial = Trial::new(&pair);
    let poses = [
        Transform::from_xyz(0., 0., 2.),
        Transform::from_xyz(0., 0., -2.).with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
    ];
    for (eye, wall, alpha) in [
        (12., -5., [0.5, 0.5]),
        (12., -5., [0., 1.]),
        (12., -5., [1., 1.]),
        (12., -5., [0., 0.]),
        (12., 0., [0.5, 0.5]),
        (12., 5., [0.5, 0.5]),
        (-12., 5., [0.75, 0.25]),
    ] {
        let frame = pair.frame(poses, eye, wall);
        trial.run(&pair, &frame, alpha.map(SurfaceFade::Uniform), None);
    }
    for poses in [
        super::crossing(),
        // Opposite colours at identical depth test the later-instance tie rule.
        [
            Transform::IDENTITY,
            Transform::from_rotation(Quat::from_xyzw(0., 1., 0., 0.)),
        ],
        super::separated(),
    ] {
        let frame = pair.frame(poses, 12., -5.);
        trial.run(
            &pair,
            &frame,
            [SurfaceFade::Uniform(0.25), SurfaceFade::Uniform(0.75)],
            None,
        );
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn atlas_clipping_resize_and_overflow() {
    let mut pair = Pair::arms(0., |_| {});
    let trial = Trial::new(&pair);
    let fades = [SurfaceFade::Uniform(0.5); 2];
    let frame = pair.frame(super::crossing(), 12., -5.);
    let dense = trial.render(&pair, &frame, fades, Storage::Dense);
    let fallback = trial.render(&pair, &frame, fades, Storage::ForceOverflow);
    dense.compare(&fallback, Some("overflow"));

    // A wider outline reaches the edge of the view before the main quads.
    let draw = pair.app.world().get::<Children>(pair.actors[0]).unwrap()[0];
    pair.app
        .world_mut()
        .get_mut::<crate::SkinnedUniforms>(draw)
        .unwrap()
        .outline_offset = 0.85;
    let poses = [
        Transform::from_xyz(-5.5, 0., 0.),
        Transform::from_xyz(4.5, 0., 0.),
    ];
    for (w, h) in [(192, 137), (SIZE, SIZE)] {
        gpu_benchmark::supervision::admit(&mut pair.app, "atlas resize").unwrap();
        for camera in pair.cameras {
            let target = super::target(&mut pair.app, w, h);
            pair.app.world_mut().entity_mut(camera).insert(target);
        }
        pair.app.update();
        let frame = pair.frame(poses, 12., -5.);
        assert_eq!(frame.wall.len(), (w * h) as usize);
        assert!(
            frame.layers[0]
                .iter()
                .step_by(w as usize)
                .flatten()
                .any(|s| s.owner != 0)
        );
        trial.run(&pair, &frame, fades, None);
    }

    // The nearest row is closer than the 0.1 near plane. The remaining
    // points fill the viewport but must stay inside the first allocation.
    let frame = pair.frame(
        [Transform::from_xyz(0., 0., 10.95), Transform::IDENTITY],
        12.,
        -5.,
    );
    trial.run(&pair, &frame, fades, None);
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter and vanilla assets under RWR_DIR"]
fn compute_matches_crossing_vanilla_characters() {
    let mut app = headless();
    let models = ["soldier_cowboy_pink.xml", "soldier_agent_female.xml"].map(|name| {
        let model = parse_voxel_model(&owners::vanilla(name)).unwrap();
        app.world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(model)
    });
    let clips = parse_animation_asset(&owners::vanilla("soldier_animations.xml")).unwrap();
    let mut pair = Pair::with_models(app, models, clips, "running", 0.);
    let trial = Trial::new(&pair);
    let sweep = |progress| SurfaceFade::Sweep {
        progress,
        bottom: 0.,
        top: 55.,
        width: 165.,
        padding: 6.,
    };
    for (name, x, z, time, progress) in [
        ("agent-behind", -10., -6., 0., 0.3),
        ("crossing", 0., 0., 0.2, 0.5),
        ("agent-ahead", 10., 6., 0.4, 0.7),
    ] {
        pair.app
            .world_mut()
            .get_mut::<crate::components::AnimationPlayer>(pair.actors[1])
            .unwrap()
            .time = time;
        let frame = pair.frame(
            [
                Transform::from_xyz(0., -28., 0.),
                Transform::from_xyz(x, -28., z),
            ],
            96.,
            -40.,
        );
        let [a, b] = &frame.layers;
        assert!(
            a.iter()
                .flatten()
                .zip(b.iter().flatten())
                .any(|(x, y)| x.owner != 0 && y.owner != 0)
        );
        trial.run(
            &pair,
            &frame,
            [sweep(progress), sweep(1. - progress)],
            Some(name),
        );
    }
}
