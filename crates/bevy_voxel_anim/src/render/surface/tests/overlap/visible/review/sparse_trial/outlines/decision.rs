//! Stage 10. Frozen opaque control, matching the Stage 8.5 black masks.
//! This measures a whole render chain, with no host expansion in the loop.
use super::*;
use competition::combined::{effects::distance, gpu};
mod timing;

const NAMES: [&str; 5] = ["classic", "main", "inner", "outer", "standard"];

fn shader() -> String {
    compact::shader_source() + "\n" + include_str!("decision/lines.wgsl")
}

struct Chain {
    filters: [(ComputePipeline, BindGroup); 3],
    deliver: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    groups: UVec2,
}

impl Chain {
    fn new(world: &World, surface: &Surface, near: f32, widths: &[f32]) -> Self {
        let device = world.resource::<RenderDevice>();
        let size = surface.layout.size;
        let bins = tiles::Directory::outlines(
            &surface.layout,
            near,
            widths,
            device.limits().max_storage_buffer_binding_size,
        )
        .upload(device);
        let module = |source: String| {
            device.create_and_validate_shader_module(ShaderModuleDescriptor {
                label: Some("outline comparison"),
                source: ShaderSource::Wgsl(source.into()),
            })
        };
        let lines = module(shader());
        let filters = [1u32, 2, 3].map(|bits| {
            let pipe = device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some("opaque contour composition"),
                layout: None,
                module: &lines,
                entry_point: Some("contour_view"),
                compilation_options: PipelineCompilationOptions {
                    constants: &[
                        ("STORAGE_SIDE", f64::from(TILE)),
                        ("TILE_SIDE", 16.),
                        (
                            "LEGACY_GAP",
                            f64::from(u8::from(std::env::var_os("RWR_LEGACY_GAP").is_some())),
                        ),
                        ("INNER", f64::from(bits & 1)),
                        ("OUTER", f64::from(bits >> 1)),
                    ],
                    ..default()
                },
                cache: None,
            });
            let group = surface
                .frame(world)
                .order_bindings(&pipe, &surface.output, Some(&bins));
            (pipe, group)
        });
        let gpu = device.wgpu_device();
        let deliver = gpu::pipeline(
            gpu,
            &module(include_str!("decision/deliver.wgsl").into()),
            Some(TextureFormat::Rgba16Float),
        );
        let width = device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&size.x),
            usage: BufferUsages::UNIFORM,
        });
        let group = gpu.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &deliver.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: surface.output.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: width.as_entire_binding(),
                },
            ],
        });
        eprintln!(
            "decision,{},{},{},{},{}",
            size.x,
            size.y,
            widths.len(),
            bins.buffer.size(),
            surface.layout.pages.len()
        );
        Self {
            filters,
            deliver,
            group,
            groups: UVec2::new(size.x.div_ceil(16), size.y.div_ceil(16)),
        }
    }

    fn filter(&self, encoder: &mut CommandEncoder, index: usize) {
        let (pipe, group) = &self.filters[index];
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &**group, &[]);
        pass.dispatch_workgroups(self.groups.x, self.groups.y, 4);
    }

    fn draw(&self, encoder: &mut CommandEncoder, target: &Reference) {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target.colour,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(default()),
                    store: StoreOp::Store,
                },
            })],
            ..default()
        });
        pass.set_pipeline(&self.deliver);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn mismatch(main: &audit::Snapshot, surface: &Surface, i: usize, near: f32) {
    let size = surface.layout.size;
    let sample = u32::try_from(i).unwrap();
    let (x, y, lane) = (sample / 4 % size.x, sample / 4 / size.x, sample % 4);
    eprintln!("position,{x},{y},{lane},near={near}");
    for (draw, &rect) in surface.layout.words.iter().enumerate() {
        let [left, top, right, bottom, ..] = rect;
        if !(left..right).contains(&x) || !(top..bottom).contains(&y) {
            continue;
        }
        let Some(dst) = main.at(rect, x, y, lane) else {
            continue;
        };
        eprintln!("draw,{draw},dst={}", dst.depth);
        for sy in y.saturating_sub(2).max(top)..=(y + 2).min(bottom - 1) {
            for sx in x.saturating_sub(2).max(left)..=(x + 2).min(right - 1) {
                if let Some(src) = main.at(rect, sx, sy, lane) {
                    let gap = f64::from(near) / f64::from(dst.depth)
                        - f64::from(near) / f64::from(src.depth);
                    if (gap - 2.5).abs() < 0.01 {
                        eprintln!(
                            "threshold,{sx},{sy},{},gap64={gap},gap32={}",
                            src.depth,
                            near / dst.depth - near / src.depth
                        );
                    }
                }
            }
        }
    }
}

fn check(
    world: &World,
    surface: &Surface,
    target: &Reference,
    chain: &Chain,
    near: f32,
    widths: &[f32],
) {
    let main = audit::Snapshot::new(world, surface);
    let native = target.samples(world, surface.layout.size, None);
    assert!(
        native.iter().all(|v| v[2] == 0),
        "opaque fixture requires clear scene"
    );
    let taps = distance::contours(
        surface,
        &main,
        near,
        &native,
        std::env::var_os("RWR_LEGACY_GAP").is_none(),
    );
    for (mode, name) in NAMES.iter().enumerate().skip(2) {
        let mut transmission = vec![1f32; native.len()];
        for &[i, owner, channel, radius] in &taps {
            if (mode - 1) & (1 << channel) == 0 {
                continue;
            }
            let w = widths[owner as usize] * if channel == 0 { 0.5 } else { 1. };
            transmission[i as usize] *= 1. - distance::coverage(w, radius);
        }
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        chain.filter(&mut encoder, mode - 2);
        chain.draw(&mut encoder, target);
        let actual = target.read_lanes(world, surface.layout.size, encoder);
        let mut peak = [0f32; 4];
        let mut bad = 0usize;
        let mut ink = 0usize;
        for (i, ((sample, body), t)) in actual.iter().zip(&native).zip(transmission).enumerate() {
            ink += usize::from(t < 1.);
            let mut wrong = false;
            for (i, (v, src)) in sample[0]
                .to_le_bytes()
                .into_iter()
                .zip(body[0].to_le_bytes())
                .enumerate()
            {
                let expected = f32::from(src) * t + if i == 3 { 255. * (1. - t) } else { 0. };
                let err = (f32::from(v) - expected).abs();
                wrong |= err > 1.1;
                peak[i] = peak[i].max(err);
            }
            if wrong && bad < 3 {
                eprintln!(
                    "delta,{i},{:?},{:?},{t}",
                    sample[0].to_le_bytes(),
                    body[0].to_le_bytes()
                );
                mismatch(&main, surface, i, near);
            }
            bad += usize::from(wrong);
        }
        eprintln!("lanes,{},{},{ink},{bad},{peak:?}", name, native.len());
        assert_eq!(bad, 0, "unexpected colour or alpha above one byte");
    }
}

pub(super) fn run(app: &mut App, surface: &Surface, target: &Reference) {
    let task = std::env::var("RWR_OUTLINE_PASS").unwrap();
    if task != "decision" {
        supervision::admit_timing(app, "outline comparison").unwrap();
        app.update();
        memory_readings(app, "before");
    }
    if std::env::var_os("RWR_OUTLINE_INDIRECT").is_some() {
        assert_eq!(task, "decision");
        let size = surface.layout.size;
        for main in [false, true] {
            select(app, main);
            let world = app.sub_app(RenderApp).world();
            let direct = target.samples(world, size, None);
            let world = app.sub_app_mut(RenderApp).world_mut();
            let device = world.resource::<RenderDevice>().clone();
            for (_, draw) in &mut world.resource_mut::<Route>().draws {
                draw.prepare_indirect(&device, main);
            }
            let indirect = target.samples(world, size, None);
            assert!(direct == indirect, "indirect control changed coverage");
            eprintln!("indirect,{main},{}", world.resource::<Route>().draws.len());
        }
    } else {
        select(app, true);
    }
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let near = world
        .get::<ExtractedView>(route.view)
        .unwrap()
        .clip_from_view
        .w_axis
        .z;
    let widths = distance::widths(app);
    let chain = Chain::new(world, surface, near, &widths);
    if task == "decision" {
        check(world, surface, target, &chain, near, &widths);
        // Change only the appearance row on this same frozen extraction.
        if std::env::var_os("RWR_OUTLINE_PULSE").is_some() {
            let mut pulse = widths.clone();
            pulse[0] = if widths[0] < 3. { 4. } else { 1.25 };
            let flash = Chain::new(world, surface, near, &pulse);
            check(world, surface, target, &flash, near, &pulse);
            check(world, surface, target, &chain, near, &widths);
        }
    } else {
        timing::measure(app, surface, target, &chain, task == "decision-gpu");
        app.update();
        memory_readings(app, "after");
    }
}

#[test]
fn decision_shaders_validate() {
    for source in [shader(), include_str!("decision/deliver.wgsl").into()] {
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}
