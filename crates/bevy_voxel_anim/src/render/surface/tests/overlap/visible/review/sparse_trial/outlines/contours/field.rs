//! Plan 33. One main-only cloud, no competing characters. Compare a bounded
//! external jump flood with exhaustive tiled search on the same surface.
use super::*;
pub(in super::super::super) mod glow;

const METHODS: [&str; 4] = ["exact-disk", "jump-disk", "exact-square", "jump-square"];

fn shader() -> String {
    compact::shader_source() + "\n" + include_str!("field.wgsl")
}

struct Field {
    origin: UVec2,
    size: UVec2,
    radius: u32,
    // Two ping-pong buffers. Each path ends in the first.
    result: Buffer,
    paths: [Vec<(ComputePipeline, BindGroup)>; 4],
}

struct Inputs<'a> {
    device: &'a RenderDevice,
    surface: &'a Surface,
    jobs: Buffer,
    window: [u32; 6],
    buffers: [Buffer; 2],
}

impl<'a> Inputs<'a> {
    fn new(
        world: &'a World,
        surface: &'a Surface,
        origin: UVec2,
        size: UVec2,
        draw: usize,
    ) -> Self {
        let device = world.resource::<RenderDevice>();
        let bytes = u64::from(size.x) * u64::from(size.y) * 16;
        assert!(bytes <= device.limits().max_storage_buffer_binding_size);
        let screen = surface.layout.size;
        Self {
            device,
            surface,
            jobs: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("field cloud"),
                contents: bytemuck::bytes_of(&surface.frame(world).jobs()(draw)),
                usage: BufferUsages::STORAGE,
            }),
            window: [origin.x, origin.y, size.x, size.y, screen.x, 0],
            buffers: std::array::from_fn(|_| {
                device.create_buffer(&BufferDescriptor {
                    label: Some("per-sample seed IDs"),
                    size: bytes,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            }),
        }
    }

    fn bind(
        &self,
        kernel: ComputePipeline,
        size: UVec2,
        step: u32,
        output: usize,
        surface: bool,
        read_previous: bool,
    ) -> (ComputePipeline, BindGroup) {
        let mut words = self.window;
        words[2] = size.x;
        words[3] = size.y;
        words[5] = step;
        let uniform = self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("outline field window"),
            contents: bytemuck::cast_slice(&words),
            usage: BufferUsages::UNIFORM,
        });
        let scratch = &self.surface.scratch;
        let mut bindings = vec![(12, &uniform), (15, &self.buffers[output])];
        if surface {
            bindings.extend([
                (9, &self.jobs),
                (11, &scratch.pool.as_ref().unwrap().slots),
                (13, &scratch.winners),
            ]);
        }
        if read_previous {
            bindings.push((16, &self.buffers[1 - output]));
        }
        let entries = bindings
            .into_iter()
            .map(|(binding, b)| wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let group = self.device.create_bind_group(
            "outline field",
            &kernel.get_bind_group_layout(0).into(),
            &entries,
        );
        (kernel, group)
    }

    fn path(
        &self,
        module: &wgpu::ShaderModule,
        radius: u32,
        method: usize,
    ) -> Vec<(ComputePipeline, BindGroup)> {
        let pipeline = |entry| {
            self.device
                .create_compute_pipeline(&RawComputePipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    module,
                    entry_point: Some(entry),
                    compilation_options: PipelineCompilationOptions {
                        constants: &[
                            ("STORAGE_SIDE", f64::from(TILE)),
                            ("REACH", f64::from(radius)),
                            ("BOX_DISTANCE", f64::from(u8::from(method >= 2))),
                        ],
                        ..default()
                    },
                    cache: None,
                })
        };
        let pass = |kernel: ComputePipeline, step: u32, output: usize| {
            self.bind(
                kernel,
                UVec2::new(self.window[2], self.window[3]),
                step,
                output,
                true,
                step != 0,
            )
        };
        if method.is_multiple_of(2) {
            return vec![pass(pipeline("exact_field"), 0, 0)];
        }
        let flood = pipeline("propagate");
        let jumps = radius.ilog2() + 1;
        let mut output = usize::from(jumps % 2 == 1);
        let mut passes = vec![pass(pipeline("boundary"), 0, output)];
        for shift in (0..jumps).rev() {
            output = 1 - output;
            passes.push(pass(flood.clone(), 1 << shift, output));
        }
        assert_eq!(output, 0);
        passes
    }
}

impl Field {
    fn new(world: &World, surface: &Surface, radius: u32) -> Self {
        assert!(radius.is_power_of_two() && radius <= 16);
        let device = world.resource::<RenderDevice>();
        let [x, y, right, bottom, ..] = surface.layout.words[0];
        let origin = UVec2::new(x.saturating_sub(radius), y.saturating_sub(radius));
        let screen = surface.layout.size;
        let size = (UVec2::new(right, bottom) + radius).min(screen) - origin;
        let bytes = u64::from(size.x) * u64::from(size.y) * 16;
        let limits = device.limits();
        assert!(limits.max_compute_workgroup_storage_size >= 48 * 48 * 4);
        assert!(limits.max_compute_invocations_per_workgroup >= 256);
        assert!(
            limits.max_compute_workgroup_size_x >= 16 && limits.max_compute_workgroup_size_y >= 16
        );
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("external field"),
            source: ShaderSource::Wgsl(shader().into()),
        });
        let inputs = Inputs::new(world, surface, origin, size, 0);
        eprintln!("field_window,{radius},{},{},{bytes}", size.x, size.y);
        let paths = std::array::from_fn(|i| inputs.path(&module, radius, i));
        let [result, _] = inputs.buffers;
        Self {
            origin,
            size,
            radius,
            result,
            paths,
        }
    }

    fn dispatch(&self, encoder: &mut CommandEncoder, method: usize) {
        for (pipeline, group) in &self.paths[method] {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(self.size.x.div_ceil(16), self.size.y.div_ceil(16), 4);
        }
    }

    fn capture(&self, world: &World, method: usize) -> Vec<u32> {
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        encoder.clear_buffer(&self.result, 0, None);
        self.dispatch(&mut encoder, method);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        read(world, &self.result, self.result.size())
    }
}

fn distance(a: u32, b: u32, width: u32, square: bool) -> (u32, u32) {
    let x = (a % width).abs_diff(b % width);
    let y = (a / width).abs_diff(b / width);
    let d2 = x * x + y * y;
    (if square { x.max(y).pow(2) } else { d2 }, d2)
}

// No seed extraction or tiling in the CPU oracle. Break ties first by
// Euclidean distance, then screen order, independently for each lane.
fn nearest(plane: &Plane<'_>, pixel: u32, lane: u32, radius: u32, square: bool) -> u32 {
    let [left, top, right, bottom, ..] = plane.rect;
    let (x, y) = (pixel % plane.width, pixel / plane.width);
    let mut best = ((u32::MAX, u32::MAX), NONE);
    for row in top.max(y.saturating_sub(radius))..bottom.min(y + radius + 1) {
        for col in left.max(x.saturating_sub(radius))..right.min(x + radius + 1) {
            let src = row * plane.width + col;
            let d = distance(src, pixel, plane.width, square);
            if d.0 <= radius * radius && (d, src) < best && plane.hit(src, lane).is_some() {
                best = (d, src);
            }
        }
    }
    best.1
}

fn verify(world: &World, field: &Field, plane: &Plane<'_>) {
    let [disk, jump_disk, box_exact, jump_box] = std::array::from_fn(|i| field.capture(world, i));
    let mut data = Vec::new();
    let mut checked = 0;
    let radius = field.radius;
    for i in 0..disk.len() {
        let local = u32::try_from(i).unwrap() / 4;
        let p = field.origin + UVec2::new(local % field.size.x, local / field.size.x);
        let pixel = p.y * plane.width + p.x;
        let lane = u32::try_from(i % 4).unwrap();
        let index = pixel * 4 + lane;
        if plane.hit(pixel, lane).is_some() {
            assert_eq!(
                [disk[i], jump_disk[i], box_exact[i], jump_box[i]],
                [NONE; 4]
            );
            continue;
        }
        let mut flags = 0;
        for (square, exact, jump) in [
            (false, disk[i], jump_disk[i]),
            (true, box_exact[i], jump_box[i]),
        ] {
            if index.is_multiple_of(997) || (exact != NONE && index.is_multiple_of(71)) {
                assert_eq!(exact, nearest(plane, pixel, lane, radius, square));
                checked += 1;
            }
            if exact == NONE {
                assert_eq!(jump, NONE);
                continue;
            }
            let hit = |src| {
                let candidate = plane.hit(src, lane).unwrap();
                assert_eq!(candidate.owner & 1, 1);
                let d = distance(src, pixel, plane.width, square);
                assert!((1..=radius * radius).contains(&d.0));
                ((d, src), candidate.owner)
            };
            let (key, owner) = hit(exact);
            if jump != NONE {
                let (approx, other) = hit(jump);
                assert!(key <= approx);
                if owner != other {
                    flags |= 1 << u32::from(square);
                }
            }
        }
        if box_exact[i] == NONE {
            assert_eq!(disk[i], NONE);
        } else {
            data.push([
                index,
                disk[i],
                jump_disk[i],
                box_exact[i],
                jump_box[i],
                flags,
            ]);
        }
    }
    assert!(checked > 0 && data.iter().any(|r| r[1] != NONE));
    let path = std::path::PathBuf::from(std::env::var_os("RWR_CONTOURS").unwrap());
    std::fs::File::create_new(path.with_extension(format!("r{radius}.bin")))
        .unwrap()
        .write_all(bytemuck::cast_slice(&data))
        .unwrap();
    eprintln!("field_check,{radius},{},{checked}", data.len());
}

pub(in super::super) fn run(app: &mut App, surface: &Surface) {
    assert_eq!(surface.fades.len(), 1);
    let timing = std::env::var("RWR_OUTLINE_PASS").unwrap() == "field-gpu";
    if timing {
        supervision::admit_timing(app, "field timings").unwrap();
        app.update();
        memory_readings(app, "before");
    }
    select(app, true);
    let world = app.sub_app(RenderApp).world();
    let main = Snapshot::new(world, surface);
    let plane = Plane {
        rect: surface.layout.words[0],
        width: surface.layout.size.x,
        samples: &main,
    };
    for r in [2, 4, 16] {
        let field = Field::new(world, surface, r);
        if timing {
            dilation::measure(world, METHODS, r, 12, |encoder, method| {
                field.dispatch(encoder, method);
            });
        } else {
            verify(world, &field, &plane);
        }
    }
    if timing {
        app.update();
        memory_readings(app, "after");
    }
}

#[test]
fn field_shader_validates() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

#[test]
fn square_distance_prefers_the_closest_face_over_a_corner() {
    assert_eq!(distance(0, 22, 10, true), (4, 8));
    assert_eq!(distance(0, 22, 10, false), (8, 8));
    assert!(distance(0, 20, 10, true) < distance(0, 22, 10, true));
}
