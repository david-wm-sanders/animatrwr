//! Plan 33 Stage 3. Test-only, one cloud and one frozen camera. Gather
//! the control first, then keep only the unmodified main winners on the GPU.
pub(super) mod dilation;
pub(super) mod field;
use super::*;
use audit::Snapshot;
use std::io::Write;

const NONE: u32 = u32::MAX;
const EXTERIOR: usize = 5;

fn shader() -> String {
    compact::shader_source() + "\n" + include_str!("contours.wgsl")
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Settings {
    size: [u32; 2],
    near: f32,
    focal: f32,
    gap: f32,
    slope: f32,
    adaptive: u32,
    exterior: u32,
}

impl Settings {
    fn variants(view: &ExtractedView) -> [Self; 6] {
        let size = view.viewport.zw();
        let clip = view.clip_from_view;
        assert_eq!(clip.z_axis.z, 0.);
        assert_eq!(clip.z_axis.w, -1.);
        let base = Self {
            size: size.to_array(),
            near: clip.w_axis.z,
            focal: clip.y_axis.y * f32::from(u16::try_from(size.y).unwrap()) * 0.5,
            gap: 2.5,
            slope: 0.,
            adaptive: 0,
            exterior: 0,
        };
        [
            Self { gap: 1.5, ..base },
            base,
            Self { gap: 4., ..base },
            Self { slope: 1., ..base },
            Self {
                adaptive: 1,
                ..base
            },
            Self {
                exterior: 1,
                ..base
            },
        ]
    }
}

struct Search {
    kernel: ComputePipeline,
    jobs: Buffer,
    output: Buffer,
}

impl Search {
    fn new(world: &World, surface: &Surface) -> Self {
        let device = world.resource::<RenderDevice>();
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("exhaustive outline reference"),
            source: ShaderSource::Wgsl(shader().into()),
        });
        let kernel = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("draw_contours"),
            compilation_options: PipelineCompilationOptions {
                constants: &[("STORAGE_SIDE", f64::from(TILE))],
                ..default()
            },
            cache: None,
        });
        let jobs = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("contour source"),
            contents: bytemuck::bytes_of(&surface.frame(world).jobs()(0)),
            usage: BufferUsages::STORAGE,
        });
        let output = device.create_buffer(&BufferDescriptor {
            label: Some("one source pixel per lane"),
            size: surface.output.size() / 2,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Self {
            kernel,
            jobs,
            output,
        }
    }

    fn run(&self, world: &World, surface: &Surface, settings: Settings) -> Vec<u32> {
        let device = world.resource::<RenderDevice>();
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("contour settings"),
            contents: bytemuck::bytes_of(&settings),
            usage: BufferUsages::UNIFORM,
        });
        let pool = surface.scratch.pool.as_ref().unwrap();
        let group = device.create_bind_group(
            "exhaustive contour lookup",
            &self.kernel.get_bind_group_layout(0).into(),
            &DynamicBindGroupEntries::new_with_indices((
                (8, self.output.as_entire_binding()),
                (9, self.jobs.as_entire_binding()),
                (11, pool.slots.as_entire_binding()),
                (12, params.as_entire_binding()),
                (13, surface.scratch.winners.as_entire_binding()),
            )),
        );
        let mut encoder = device.create_command_encoder(&default());
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.kernel);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(
                settings.size[0].div_ceil(TILE),
                settings.size[1].div_ceil(TILE),
                1,
            );
        }
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        read(world, &self.output, self.output.size())
    }
}

// Offline review records only. Each lane retains the two hardware colours.
// Squared distances allow all smaller integer radii to share one search.
// The high bit diagnoses a bone change and never influences the search.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Lane {
    index: u32,
    main: [u8; 4],
    old: [u8; 4],
    distances: [u8; 6],
    bone: u8,
    old_outline: u8,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Recover the original byte channels from the packed linear overlay"
)]
fn colour(rgba: [u16; 4]) -> [u8; 4] {
    audit::rgba(rgba).map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
}

struct Plane<'a> {
    rect: [u32; 8],
    width: u32,
    samples: &'a Snapshot,
}
impl Plane<'_> {
    fn hit(&self, pixel: u32, lane: u32) -> Option<compact::DepthOwner> {
        let (x, y) = (pixel % self.width, pixel / self.width);
        let [left, top, right, bottom, ..] = self.rect;
        if !(left..right).contains(&x) || !(top..bottom).contains(&y) {
            return None;
        }
        self.samples.at(self.rect, x, y, lane)
    }

    // Scan the complete clipped disk on the CPU for a deterministic subset.
    // Deliberately ignore workgroups, early-outs by best distance and halo culling.
    fn oracle(&self, pixel: u32, lane: u32, rule: Settings) -> u32 {
        let target = self.hit(pixel, lane);
        if target.is_none() != (rule.exterior != 0) {
            return NONE;
        }
        let (x, y) = (pixel % self.width, pixel / self.width);
        let radius = if rule.exterior == 0 { 5 } else { 10 };
        let mut best = (u32::MAX, u32::MAX, NONE);
        for row in y.saturating_sub(radius)..=(y + radius).min(rule.size[1] - 1) {
            for col in x.saturating_sub(radius)..=(x + radius).min(self.width - 1) {
                let d2 = x.abs_diff(col).pow(2) + y.abs_diff(row).pow(2);
                if d2 == 0 || d2 > radius * radius {
                    continue;
                }
                let source = row * self.width + col;
                let Some(hit) = self.hit(source, lane) else {
                    continue;
                };
                if let Some(dst) = target
                    && !eligible(rule, dst.depth, hit.depth, d2)
                {
                    continue;
                }
                best = best.min((d2, !hit.depth.to_bits(), source));
            }
        }
        best.2
    }
}

fn eligible(rule: Settings, back: f32, front: f32, d2: u32) -> bool {
    if front <= back {
        return false;
    }
    let distance = f32::from(u16::try_from(d2).unwrap()).sqrt();
    let z = rule.near / front;
    let spacing = rule.focal / z;
    let rise = (distance / spacing - 1.).max(0.) * rule.slope;
    rule.near / back.max(1e-30) - z >= rule.gap + rise
        && (rule.adaptive == 0 || distance <= (0.2 * spacing).clamp(1., 5.))
}

fn validate(
    plane: &Plane,
    records: &mut [Lane],
    sources: &[u32],
    mode: usize,
    rule: Settings,
    bones: &[u8],
) {
    let mut checked = 0;
    let mut marked = 0;
    for (record, &source) in records.iter_mut().zip(sources) {
        let (pixel, lane) = (record.index / 4, record.index % 4);
        if record.index.is_multiple_of(997) || (source != NONE && record.index.is_multiple_of(71)) {
            assert_eq!(
                source,
                plane.oracle(pixel, lane, rule),
                "mode {mode}, lane {}",
                record.index
            );
            checked += 1;
        }
        if source == NONE {
            continue;
        }
        let hit = plane.hit(source, lane).unwrap();
        let d2 = (source % plane.width).abs_diff(pixel % plane.width).pow(2)
            + (source / plane.width).abs_diff(pixel / plane.width).pow(2);
        assert!(d2 > 0 && hit.owner & 1 == 1);
        let mut value = u8::try_from(d2).unwrap();
        if mode == EXTERIOR {
            assert!(d2 <= 100 && record.bone == u8::MAX);
        } else {
            let dst = plane.hit(pixel, lane).unwrap();
            assert!(d2 <= 25 && eligible(rule, dst.depth, hit.depth, d2));
            if record.bone != bones[((hit.owner - 1) >> 1) as usize] {
                value |= 128;
            }
        }
        record.distances[mode] = value;
        marked += 1;
    }
    eprintln!("contour,{mode},{marked},{checked}");
}

pub(super) fn draw(app: &mut App, surface: &Surface) {
    assert_eq!(surface.fades.len(), 1, "one isolated cloud per reference");
    select(app, false);
    let original = Snapshot::new(app.sub_app(RenderApp).world(), surface);
    select(app, true);
    let world = app.sub_app(RenderApp).world();
    let main = Snapshot::new(world, surface);
    let route = world.resource::<Route>();
    let actor = root(app.world(), world, route.draws[0].0);
    let model = &app
        .world()
        .get::<crate::components::VoxelModelRef>(actor)
        .unwrap()
        .0;
    let bones = app
        .world()
        .resource::<Assets<VoxelModelAsset>>()
        .get(model)
        .unwrap()
        .points
        .iter()
        .map(|p| u8::try_from(p.bone_index).unwrap())
        .collect::<Vec<_>>();
    let rect = surface.layout.words[0];
    let width = surface.layout.size.x;
    let plane = Plane {
        rect,
        width,
        samples: &main,
    };
    let old = Plane {
        rect,
        width,
        samples: &original,
    };
    let mut records = main
        .overlay
        .iter()
        .enumerate()
        .map(|(i, &rgba)| {
            let index = u32::try_from(i).unwrap();
            let (pixel, lane) = (index / 4, index % 4);
            let bone = plane.hit(pixel, lane).map_or(u8::MAX, |hit| {
                assert_eq!(hit.owner & 1, 1);
                bones[((hit.owner - 1) >> 1) as usize]
            });
            Lane {
                index,
                main: colour(rgba),
                old: colour(original.overlay[i]),
                distances: [0; 6],
                bone,
                old_outline: u8::from(old.hit(pixel, lane).is_some_and(|hit| hit.owner & 1 == 0)),
            }
        })
        .collect::<Vec<_>>();
    let search = Search::new(world, surface);
    let view = world.get::<ExtractedView>(route.view).unwrap();
    for (mode, rule) in Settings::variants(view).into_iter().enumerate() {
        let sources = search.run(world, surface, rule);
        assert_eq!(sources.len(), records.len());
        validate(&plane, &mut records, &sources, mode, rule, &bones);
    }
    records.retain(|r| r.bone != u8::MAX || r.old_outline != 0 || r.distances[EXTERIOR] != 0);
    let path = std::env::var_os("RWR_CONTOURS").unwrap();
    std::fs::File::create_new(path)
        .unwrap()
        .write_all(bytemuck::cast_slice(&records))
        .unwrap();
}

#[test]
fn exhaustive_shader_is_valid() {
    let module = naga::front::wgsl::parse_str(&shader()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

#[test]
fn slope_and_spacing_preserve_the_front_surface() {
    let fixed = Settings {
        size: [20, 20],
        near: 1.,
        focal: 10.,
        gap: 2.5,
        slope: 0.,
        adaptive: 0,
        exterior: 0,
    };
    let slope = Settings { slope: 1., ..fixed };
    let adaptive = Settings {
        adaptive: 1,
        ..fixed
    };
    let (front, back) = (1. / 10., 1. / 14.);
    assert!(!eligible(fixed, front, back, 1));
    assert!(!eligible(fixed, front, front, 1));
    assert!(eligible(fixed, back, front, 16));
    assert!(!eligible(slope, back, front, 16));
    assert!(eligible(slope, 1. / 20., front, 16));
    assert!(eligible(adaptive, back, front, 1));
    assert!(!eligible(adaptive, back, front, 4));
}
