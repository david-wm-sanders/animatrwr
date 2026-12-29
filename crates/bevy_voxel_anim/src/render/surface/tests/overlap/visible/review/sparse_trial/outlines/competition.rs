//! Stage 6 replays the same exposed samples through four candidate budgets.
//! Timings exclude capture, CPU preparation, readback and the reference.
pub(super) mod combined;
mod fused;
mod relative;
mod reuse;
mod tiles;

use super::*;
use crate::render::surface::tests::outlines::jumps::STEPS;
use std::io::Write;

const NAMES: [&str; 4] = ["nearest", "weighted", "two", "four"];
const COUNTS: [u32; 4] = [1, 1, 2, 4];
const SHADER: &str = include_str!("competition/owners.wgsl");

type Layer = Vec<[u32; 3]>; // reverse-Z bits, linear RGBA8, independent C glow bits

struct Scene {
    size: UVec2,
    layers: Vec<Layer>,
    wall: Vec<u32>,
}

impl Scene {
    fn window(surface: &Surface) -> (UVec2, UVec2, UVec2) {
        let screen = surface.layout.size;
        let mut start = screen;
        let mut end = UVec2::ZERO;
        for &[x, y, r, b, ..] in &surface.layout.words {
            start = start.min(UVec2::new(x, y));
            end = end.max(UVec2::new(r, b));
        }
        let pad = UVec2::splat(20);
        let origin = start.saturating_sub(pad) / 2 * 2;
        let end = (end + pad).min(screen);
        let size = UVec2::new(end.x.next_multiple_of(2), end.y.next_multiple_of(2)) - origin;
        (origin, end, size)
    }
    fn capture(world: &World, surface: &Surface, reference: &Reference, visual: bool) -> Self {
        let main = audit::Snapshot::new(world, surface);
        let screen = surface.layout.size;
        let (origin, end, size) = Self::window(surface);
        let count = (size.x * size.y * 4) as usize;
        let mut layers = Vec::new();
        let mut wall = vec![0; count];
        for (draw, &rect) in surface.layout.words.iter().enumerate() {
            let mut layer = vec![[0; 3]; count];
            let [left, top, right, bottom, ..] = rect;
            let native = visual.then(|| reference.samples(world, screen, Some(draw)));
            if visual {
                // A wall can also cover the halo outside a character's main rectangle.
                if draw == 0 {
                    let data = native.as_ref().unwrap();
                    for y in origin.y..end.y {
                        for x in origin.x..end.x {
                            for lane in 0..4 {
                                let i =
                                    (((y - origin.y) * size.x + x - origin.x) * 4 + lane) as usize;
                                wall[i] = data[((y * screen.x + x) * 4 + lane) as usize][2];
                            }
                        }
                    }
                }
                let glow = contours::field::glow::halo(world, surface, draw, origin, size, false);
                assert_eq!(glow.len(), count);
                assert!(glow.iter().any(|w| *w > 0.99));
                for (s, w) in layer.iter_mut().zip(glow) {
                    assert!((0.0..=1.0).contains(&w));
                    s[2] = w.to_bits();
                }
            }
            for y in top..bottom {
                for x in left..right {
                    for lane in 0..4 {
                        let i = (((y - origin.y) * size.x + x - origin.x) * 4 + lane) as usize;
                        if let Some(hit) = main.at(rect, x, y, lane) {
                            assert!(hit.depth > 0.);
                            layer[i][0] = hit.depth.to_bits();
                        }
                        if let Some(data) = &native {
                            let sample = data[((y * screen.x + x) * 4 + lane) as usize];
                            assert_eq!(sample[1], layer[i][0]);
                            layer[i][1] = sample[0];
                            assert_eq!(wall[i], sample[2]);
                        }
                    }
                }
            }
            layers.push(layer);
        }
        assert!((1..=3).contains(&layers.len()));
        Self { size, layers, wall }
    }

    // Independent rows use a single analytical lane pattern, replicated at
    // 4x. The centre (32,24) is eight pixels from red and four from blue.
    fn probes() -> Self {
        let size = UVec2::new(192, 96);
        let count = (size.x * size.y * 4) as usize;
        let mut layers = vec![vec![[0; 3]; count]; 5];
        let mut wall = vec![0; count];
        for i in 0..count {
            let x = i32::try_from(i / 4 % 192).unwrap();
            let y = i32::try_from(i / 4 / 192).unwrap();
            let case = x / 64 + 3 * (y / 48);
            let (u, v) = (x % 64 - 32, y % 48 - 24);
            let mut place = |j: usize, z: f32| layers[j][i] = [z.to_bits(), 0xff80_8080, 0];
            if (-20..=-8).contains(&u) && v.abs() <= 9 {
                place(0, if case == 1 { 0.2 } else { 0.8 });
            }
            if (4..=16).contains(&u) && v.abs() <= 9 {
                place(1, 0.5);
            }
            if matches!(case, 2 | 4) && u.abs() <= 2 && (-13..=-6).contains(&v) {
                place(2, 0.3);
            }
            if case == 3 && u.abs() <= 1 {
                wall[i] = 0.9f32.to_bits();
            }
            if case == 4 {
                if u.abs() <= 2 && (5..=12).contains(&v) {
                    place(3, 0.4);
                }
                if u == -7 && v == 0 {
                    place(4, 0.1);
                }
            }
            // Last cell has matching depths and a second red style on
            // the same body, closer than the wide red region.
            if case == 5 {
                if u <= -8 && layers[0][i][0] != 0 {
                    layers[0][i][0] = 0.5f32.to_bits();
                }
                if (-7..=-3).contains(&u) && v.abs() <= 6 {
                    layers[4][i] = [0.5f32.to_bits(), 0xff20_80ff, 0];
                }
            }
        }
        Self { size, layers, wall }
    }

    fn boundaries(&self) -> Vec<u32> {
        let mut masks = vec![0; self.wall.len()];
        let stride = self.size.x as usize * 4;
        for (j, layer) in self.layers.iter().enumerate() {
            let visible = |i: usize| layer[i][0] > self.wall[i];
            for (i, mask) in masks.iter_mut().enumerate() {
                if visible(i)
                    && (i % stride < 4
                        || i % stride >= stride - 4
                        || i < stride
                        || i + stride >= layer.len()
                        || [i - 4, i + 4, i - stride, i + stride]
                            .iter()
                            .any(|&n| !visible(n)))
                {
                    *mask |= 1 << j;
                }
            }
        }
        masks
    }
}

enum SeedPath<'a> {
    Dense,
    Relative,
    ExplicitPair,
    Tiles(&'a Buffer),
}

struct Propagation {
    kernel: ComputePipeline,
    passes: Vec<BindGroup>,
    groups: UVec2,
}

impl Propagation {
    fn new(
        device: &RenderDevice,
        module: &wgpu::ShaderModule,
        input: &Buffer,
        scratch: &[Buffer; 2],
        size: UVec2,
        (mode, pulse): (usize, u32),
        path: SeedPath<'_>,
    ) -> Self {
        // Oversized jumps retain the absolute format rather than wrapping
        // an offset into the next row or owner. The input mask has 32 bits.
        let pair = matches!(path, SeedPath::ExplicitPair);
        let relative = (pair || matches!(path, SeedPath::Relative)) && relative::fits(&STEPS);
        assert!(!pair || (relative && mode == 2));
        let kernel = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some(NAMES[mode]),
            layout: None,
            module,
            entry_point: Some(if matches!(path, SeedPath::Tiles(_)) {
                "propagate_tiles"
            } else {
                "propagate_owners"
            }),
            compilation_options: PipelineCompilationOptions {
                constants: &[
                    ("K", f64::from(COUNTS[mode])),
                    ("EXPLICIT_PAIR", f64::from(u8::from(pair))),
                    ("RELATIVE", f64::from(u8::from(relative))),
                    ("WEIGHTED", f64::from(u8::from(mode == 1))),
                ],
                ..default()
            },
            cache: None,
        });
        let layout = kernel.get_bind_group_layout(0).into();
        let passes = STEPS
            .into_iter()
            .enumerate()
            .map(|(i, step)| {
                let params = device.create_buffer_with_data(&BufferInitDescriptor {
                    label: None,
                    contents: bytemuck::cast_slice(&[size.x, size.y, step, pulse]),
                    usage: BufferUsages::UNIFORM,
                });
                let src = if i == 0 { input } else { &scratch[(i - 1) % 2] };
                if let SeedPath::Tiles(tiles) = path {
                    return device.create_bind_group(
                        "tiled propagation",
                        &layout,
                        &BindGroupEntries::sequential((
                            params.as_entire_binding(),
                            src.as_entire_binding(),
                            scratch[i % 2].as_entire_binding(),
                            tiles.as_entire_binding(),
                        )),
                    );
                }
                device.create_bind_group(
                    "owner propagation",
                    &layout,
                    &BindGroupEntries::sequential((
                        params.as_entire_binding(),
                        src.as_entire_binding(),
                        scratch[i % 2].as_entire_binding(),
                    )),
                )
            })
            .collect();
        Self {
            kernel,
            passes,
            groups: UVec2::new(size.x.div_ceil(16), size.y.div_ceil(16)),
        }
    }

    fn dispatch(&self, encoder: &mut CommandEncoder) {
        self.dispatch_groups(encoder, &self.passes);
    }

    // 9F. Preserve dispatch boundaries between dependent reads and writes.
    // Only the compute pass and pipeline binding span the whole chain.
    fn dispatch_single_pass(&self, encoder: &mut CommandEncoder, groups: &[BindGroup]) {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.kernel);
        for group in groups {
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(self.groups.x, self.groups.y, 4);
        }
    }

    fn dispatch_groups<'a>(
        &self,
        encoder: &mut CommandEncoder,
        groups: impl IntoIterator<Item = &'a BindGroup>,
    ) {
        for group in groups {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.kernel);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(self.groups.x, self.groups.y, 4);
        }
    }
}

// CPU colour check outside the timed region. Resolve four samples after
// tinting each owner's halo independently behind the nearest solid hit.
fn glow_colour(scene: &Scene) -> blake3::Hash {
    let mut hash = blake3::Hasher::new();
    for pixel in (0..scene.wall.len()).step_by(4) {
        let mut sum = Vec3::ZERO;
        for i in pixel..pixel + 4 {
            let mut rgb = Vec3::new(0.0103, 0.0103, 0.013);
            let mut depth = scene.wall[i];
            for (layer, tint) in
                scene
                    .layers
                    .iter()
                    .zip([Vec3::new(0.045, 0.79, 1.), Vec3::X, Vec3::Y])
            {
                rgb = rgb.lerp(tint, 0.9 * f32::from_bits(layer[i][2]));
            }
            for layer in &scene.layers {
                let [z, colour, _] = layer[i];
                if z > depth {
                    let [r, g, b, _] = colour.to_le_bytes();
                    rgb = Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.;
                    depth = z;
                }
            }
            sum += rgb;
        }
        hash.update(bytemuck::bytes_of(&(sum * 0.25).to_array()));
    }
    hash.finalize()
}

fn review_blur(
    world: &World,
    surface: &Surface,
    scene: &mut Scene,
    vertical: bool,
    exchange: bool,
) {
    let (origin, _, size) = Scene::window(surface);
    let expected = glow_colour(scene);
    if exchange {
        for (draw, layer) in scene.layers.iter_mut().enumerate() {
            let weights =
                contours::field::glow::exchange::run(world, surface, draw, origin, size, vertical);
            assert_eq!(weights.len(), layer.len());
            for (hit, w) in layer.iter_mut().zip(weights) {
                assert_eq!(hit[2], w.to_bits());
                hit[2] = w.to_bits();
            }
        }
        assert_eq!(expected, glow_colour(scene));
    } else {
        // Capture already ran the portable halo for each owner.
        for layer in &scene.layers {
            let mut hash = blake3::Hasher::new();
            for hit in layer {
                hash.update(&hit[2].to_le_bytes());
            }
            eprintln!("portable_glow,{}", hash.finalize());
        }
    }
    eprintln!(
        "blur_colour,{},{},{},{}",
        size.x,
        size.y,
        scene.layers.len(),
        expected
    );
}

pub(super) fn run(app: &mut App, surface: &Surface, reference: &Reference) {
    let task = std::env::var("RWR_OUTLINE_PASS").unwrap();
    let timing = matches!(
        task.as_str(),
        "compete-gpu"
            | "tiles-gpu"
            | "relative-gpu"
            | "fused-gpu"
            | "reuse-gpu"
            | "specialised-gpu"
            | "schedule-gpu"
            | "jump-profile"
            | "jump-share"
            | "blur-x"
            | "blur-y"
    );
    if timing {
        supervision::admit_timing(app, "competing outlines").unwrap();
        app.update();
        memory_readings(app, "before");
    }
    select(app, true);
    if matches!(task.as_str(), "distance" | "effects") {
        combined::effects::run(app, surface, reference);
        return;
    }
    let world = app.sub_app(RenderApp).world();
    let blur = matches!(task.as_str(), "blur-x" | "blur-y");
    let exchange = (blur || task == "jump-share") && wave_review::can_exchange(world);
    let mut scene = if matches!(
        task.as_str(),
        "probes"
            | "tiles-probes"
            | "relative-probes"
            | "fused-probes"
            | "reuse-probes"
            | "specialised-probes"
            | "schedule-probes"
    ) {
        Scene::probes()
    } else {
        Scene::capture(world, surface, reference, !timing || blur)
    };
    match task.as_str() {
        "blur-x" | "blur-y" => {
            review_blur(world, surface, &mut scene, task == "blur-y", exchange);
        }
        "jump-profile" | "jump-share" => reuse::profile_jumps(world, scene, exchange),
        "specialised" | "specialised-gpu" | "specialised-probes" => {
            relative::run_pair(world, &scene, timing, relative::Trial::Pair);
        }
        "schedule" | "schedule-gpu" | "schedule-probes" => {
            relative::run_pair(world, &scene, timing, relative::Trial::Schedule);
        }
        "reuse" | "reuse-gpu" | "reuse-probes" => reuse::run(world, scene, timing),
        "fused" | "fused-gpu" | "fused-probes" => fused::run(world, &scene, timing),
        "relative" | "relative-gpu" | "relative-probes" => relative::run(world, &scene, timing),
        "tiles" | "tiles-gpu" | "tiles-probes" => {
            let masks = tiles::run(world, &scene, timing);
            if task == "tiles" {
                combined::run(world, &scene, surface.layout.size, false, Some(&masks));
            }
        }
        "combined" | "mixed" => {
            combined::run(world, &scene, surface.layout.size, task == "mixed", None);
        }
        _ => {
            assert!(task == "probes" || (2..=3).contains(&scene.layers.len()));
            compare_budgets(world, &scene, timing);
        }
    }
    if timing {
        app.update();
        memory_readings(app, "after");
    }
}

fn compare_budgets(world: &World, scene: &Scene, timing: bool) {
    let size = scene.size;
    let samples = scene.wall.len();
    assert!(samples / 4 < 1 << 24);
    eprintln!("competition,{},{},{}", size.x, size.y, scene.layers.len());
    let device = world.resource::<RenderDevice>();
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("distinct outline owners"),
        source: ShaderSource::Wgsl(SHADER.into()),
    });
    let masks = scene.boundaries();
    let input = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("exposed styles by lane"),
        contents: bytemuck::cast_slice(&masks),
        usage: BufferUsages::STORAGE,
    });
    let bytes = u64::try_from(samples).unwrap() * 4;
    assert!(bytes * 4 <= device.limits().max_storage_buffer_binding_size);
    let scratch: [Buffer; 2] = std::array::from_fn(|_| {
        device.create_buffer(&BufferDescriptor {
            label: Some("distinct seed IDs"),
            size: bytes * 4,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    });
    let build = |mode, pulse| {
        Propagation::new(
            device,
            &module,
            &input,
            &scratch,
            size,
            (mode, pulse),
            SeedPath::Dense,
        )
    };
    let paths: [Propagation; 4] = std::array::from_fn(|i| build(i, 12));
    if timing {
        contours::dilation::measure(world, NAMES, 16, 8, |encoder, i| paths[i].dispatch(encoder));
        return;
    }
    let base = std::path::PathBuf::from(std::env::var_os("RWR_CONTOURS").unwrap());
    let save = |name: &str, data: &[u32]| {
        std::fs::File::create_new(base.with_extension(format!("{name}.bin")))
            .unwrap()
            .write_all(bytemuck::cast_slice(data))
            .unwrap();
    };
    save("wall", &scene.wall);
    for (i, layer) in scene.layers.iter().enumerate() {
        save(&format!("layer{i}"), bytemuck::cast_slice(layer));
    }
    let capture = |path: &Propagation, mode: usize, pulse: u32| {
        let mut encoder = device.create_command_encoder(&default());
        path.dispatch(&mut encoder);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        let data = read::<u32>(world, &scratch[1], bytes * u64::from(COUNTS[mode]));
        for (i, chunk) in data.chunks_exact(COUNTS[mode] as usize).enumerate() {
            let mut seen = 0;
            let mut empty = false;
            for &seed in chunk {
                if seed == u32::MAX {
                    empty = true;
                    continue;
                }
                assert!(
                    !empty,
                    "an empty slot terminates the shader's candidate loop"
                );
                let bit = 1 << (seed >> 24);
                assert_eq!(seen & bit, 0);
                assert_ne!(masks[(seed as usize & 0x00ff_ffff) * 4 + i % 4] & bit, 0);
                seen |= bit;
            }
        }
        save(&format!("{}-{pulse}", NAMES[mode]), &data);
    };
    for (i, path) in paths.iter().enumerate() {
        capture(path, i, 12);
    }
    for pulse in [2, 4, 6, 8, 10] {
        capture(&build(1, pulse), 1, pulse);
    }
}

#[test]
fn owner_shader_validates() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
