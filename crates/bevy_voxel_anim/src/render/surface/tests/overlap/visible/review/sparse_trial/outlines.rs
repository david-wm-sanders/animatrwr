//! Plan 33. Freeze a real extraction, then replay the exact same draw order
//! with both billboard layers and with the main instance alone. No live routes.
mod audit;
mod competition;
mod contours;
mod decision;
mod profile;
mod wave_review;
use super::*;
use bevy::render::render_phase::TrackedRenderPass;

const TILE: u32 = 8;
const SCAN: Scan = Scan::Tile16;

fn actors(app: &mut App, scene: &str) -> Vec<Entity> {
    if matches!(scene, "full" | "partial") {
        return installed_grid(app);
    }
    if matches!(scene, "touch" | "tie" | "wall") {
        let clips = app
            .world_mut()
            .resource_mut::<Assets<_>>()
            .add(crate::plugin_tests::clips());
        return [LinearRgba::RED, LinearRgba::BLUE]
            .into_iter()
            .map(|colour| {
                let mut model = crate::plugin_tests::arm();
                for p in &mut model.points {
                    p.color = colour;
                }
                let model = app.world_mut().resource_mut::<Assets<_>>().add(model);
                owners::spawn(app, model, clips.clone(), "swing", 0.)
            })
            .collect();
    }
    let clips = parse_animation_asset(&owners::vanilla("soldier_animations.xml")).unwrap();
    let clips = app.world_mut().resource_mut::<Assets<_>>().add(clips);
    if scene.starts_with("twins-") {
        let asset = parse_voxel_model(&owners::vanilla("soldier_agent_female.xml")).unwrap();
        let model = app.world_mut().resource_mut::<Assets<_>>().add(asset);
        return (0..2)
            .map(|_| owners::spawn(app, model.clone(), clips.clone(), "running", 0.))
            .collect();
    }
    let mut stems = vec![match scene {
        "cowboy" => "soldier_cowboy_pink.xml",
        "panda" => "costume_panda.xml",
        _ => "soldier_agent_female.xml",
    }];
    if matches!(scene, "pair" | "trio") {
        stems.push("costume_panda.xml");
    }
    if scene == "trio" {
        stems.push("soldier_cowboy_pink.xml");
    }
    stems
        .into_iter()
        .map(|file| {
            let model = parse_voxel_model(&owners::vanilla(file)).unwrap();
            let model = app.world_mut().resource_mut::<Assets<_>>().add(model);
            owners::spawn(app, model, clips.clone(), "running", 0.)
        })
        .collect()
}

// Match the seven Stage 1 poses in each motion strip.
fn step(scene: &str) -> f32 {
    let i = scene.split_once('-').unwrap().1.parse::<u16>().unwrap();
    assert!(i <= 6);
    f32::from(i)
}

fn running_time(scene: &str, actor: u16) -> f32 {
    match scene {
        "side" | "crossed" | "oblique" => 0.1,
        name if name.starts_with("twins-") => {
            0.09 + step(name) * 1.6 / 30. + f32::from(actor) * 0.125
        }
        name if name.starts_with("play-") => 0.09 + step(name) * 1.6 / 30.,
        _ => 0.35,
    }
}

fn camera_offset(scene: &str, columns: u16) -> Vec3 {
    match scene {
        "full" | "partial" => {
            Vec3::new(0.65, 0.8, 0.65)
                * (f32::from(columns) * 65. * 1.75)
                * if scene == "full" { 1. } else { 0.3 }
        }
        name if name.starts_with("distance-") => {
            let distance = name.split_once('-').unwrap().1.parse::<u16>().unwrap();
            assert!((48..=1200).contains(&distance));
            Vec3::Z * f32::from(distance)
        }
        "near" => Vec3::Z * 82.,
        "oblique" => Vec3::new(57., 30., 58.),
        "side" => Vec3::new(84., 0., 7.),
        "crossed" => Vec3::new(-72., 0., 40.),
        "cowboy" => Vec3::new(28., 9., 92.),
        "panda" => Vec3::Z * 106.,
        name if name.starts_with("orbit-") => {
            Quat::from_rotation_y((1.5 * step(name)).to_radians()) * Vec3::Z * 92.
        }
        name if name.starts_with("play-") => Vec3::Z * 92.,
        name if name.starts_with("zoom-") => Vec3::Z * (215. - step(name) * 22.),
        "far" => Vec3::Z * 215.,
        name if name.starts_with("twins-") => Vec3::Z * 106.,
        "pair" | "trio" => Vec3::Z * 106.,
        "touch" | "tie" | "wall" => Vec3::Z * 12.,
        _ => panic!("unknown scene"),
    }
}

fn fixture_view(scene: &str, size: UVec2) -> (App, RenderPipeline) {
    let mut app = setup(Path::Trial, false);
    if size == uhd::SIZE_4K {
        uhd::preflight(&app, false);
        // The independent 4x colour/depth reference uses 16 bytes per sample.
        let limits = app
            .sub_app(RenderApp)
            .world()
            .resource::<RenderDevice>()
            .limits();
        assert!(
            u64::from(size.x * size.y) * 64
                <= limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size)
        );
    }
    let actors = actors(&mut app, scene);
    let n = u16::try_from(actors.len()).unwrap();
    let columns = (n - 1).isqrt() + 1;
    let rows = n.div_ceil(columns);
    let grid = |i, len| (f32::from(i) - (f32::from(len) - 1.) * 0.5) * 65.;
    for (i, &actor) in (0_u16..).zip(&actors) {
        let mut pending = app
            .world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(actor)
            .unwrap();
        let sign = if i == 0 { -1. } else { 1. };
        if pending.clip_name == "running" {
            pending.time = running_time(scene, i);
        }
        pending.transform.translation = match scene {
            "full" | "partial" => {
                Vec3::new(grid(i % columns, columns), 0., grid(i / columns, rows))
            }
            name if name.starts_with("twins-") => Vec3::new(sign * 8., 0., -sign * 12.),
            "pair" => Vec3::new(sign * 6., 0., -sign * 14.),
            "trio" => [
                Vec3::new(-11., 0., 5.),
                Vec3::new(10., 0., -6.),
                Vec3::new(0., -5., -12.),
            ][usize::from(i)],
            "touch" => Vec3::X * sign * 1.75,
            _ => Vec3::ZERO,
        };
    }
    let target = Vec3::Y
        * if matches!(scene, "side" | "crossed" | "oblique") {
            26.
        } else {
            27.5
        };
    let offset = camera_offset(scene, columns);
    let target = if matches!(scene, "touch" | "tie" | "wall") {
        Vec3::Y
    } else {
        target
    };
    if scene == "wall" {
        camera_colour::panel(&mut app, Color::BLACK, 4., -1., 2., 0.24);
    }
    let camera = camera(
        &mut app,
        Transform::from_translation(target + offset).looking_at(target, Vec3::Y),
    );
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    resize_view(&mut app, camera, size);
    update_until(&mut app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .is_some_and(|r| {
                let enough = if scene == "partial" {
                    (2..actors.len()).contains(&r.expected)
                } else {
                    r.expected == actors.len()
                };
                enough && r.submitted() == r.expected && r.compacted as usize == r.expected
            })
    });
    let count = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap()
        .expected;
    ready(&mut app, Path::Trial, camera, count);
    let colour = colour_pipeline(&mut app);
    let world = app.sub_app(RenderApp).world();
    assert_eq!(world.resource::<Route>().draws.len(), count);
    eprintln!("scene,{scene},{n},{count},{size:?}");
    (app, colour)
}

fn colour_pipeline(app: &mut App) -> RenderPipeline {
    let world = app.sub_app(RenderApp).world();
    let view = world.resource::<Route>().view;
    let key = world.resource::<bevy::pbr::ViewKeyCache>()[&world
        .get::<ExtractedView>(view)
        .unwrap()
        .retained_view_entity];
    assert_eq!(key.msaa_samples(), 4);
    assert_eq!(key.target_format(), TextureFormat::Rgba16Float);
    let desc = world
        .resource::<crate::render::skinning::Pipelines>()
        .posed_descriptor(world.resource(), key);
    let id = world
        .resource::<PipelineCache>()
        .queue_render_pipeline(desc);
    update_until(app, |a| {
        a.sub_app(RenderApp)
            .world()
            .resource::<PipelineCache>()
            .get_render_pipeline(id)
            .is_some()
    });
    for _ in 0..12 {
        app.update();
    }
    let world = app.sub_app(RenderApp).world();
    world
        .resource::<PipelineCache>()
        .get_render_pipeline(id)
        .unwrap()
        .clone()
}

// Direct, unscissored reference using the ordinary posed colour pipeline.
// The entire view shares one depth test. No ownership, gather or decode.
struct Reference {
    colour: TextureView,
    depth: TextureView,
    pipeline: RenderPipeline,
}

impl Reference {
    fn new(device: &RenderDevice, size: UVec2, pipeline: RenderPipeline) -> Self {
        let target = |format| {
            device
                .create_texture(&TextureDescriptor {
                    label: Some("Plan 33 hardware reference"),
                    size: Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 4,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        Self {
            colour: target(TextureFormat::Rgba16Float),
            depth: target(TextureFormat::Depth32Float),
            pipeline,
        }
    }

    fn draw(&self, world: &World, encoder: &mut CommandEncoder, only: Option<usize>) {
        let route = world.resource::<Route>();
        let mesh = world.get::<MeshViewBindGroup>(route.view).unwrap();
        let pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("ordinary posed reference"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.colour,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(default()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        let mut pass = TrackedRenderPass::new(world.resource(), pass);
        for (i, (_, raster)) in route.draws.iter().enumerate() {
            if only.is_none_or(|selected| selected == i) {
                raster.draw_colour(&mut pass, mesh, &self.pipeline);
            }
        }
    }
}

struct Surface {
    layout: Layout,
    scratch: Scratch,
    bins: tiles::Uploaded,
    kernels: compact::Kernels,
    output: Buffer,
    fades: Vec<SurfaceFade>,
}

impl Surface {
    fn new(app: &App, capacity: u32) -> Self {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        let device = world.resource::<RenderDevice>();
        let mut layout = route
            .try_layout(
                app.world(),
                world,
                world.get(route.view).unwrap(),
                WinnerFormat::DepthOwner,
                u64::MAX,
            )
            .unwrap();
        let pool = sparse::Pool::new(device, &mut layout, TILE, capacity).unwrap();
        let bins = SCAN.directory(device, &layout).unwrap().upload(device);
        let size = layout.size;
        let scratch = Scratch::new(world, &layout, Some(pool), None);
        let output = device.create_buffer(&BufferDescriptor {
            label: Some("Plan 33 packed surface"),
            size: OutputLayout::Packed.bytes(size, &device.limits()).unwrap(),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Self {
            layout,
            scratch,
            bins,
            kernels: compact::Kernels::new(device, TILE, SCAN, true),
            output,
            fades: vec![SurfaceFade::Uniform(1.); route.draws.len()],
        }
    }

    fn frame<'a>(&'a self, world: &'a World) -> Frame<'a> {
        Frame {
            world,
            layout: &self.layout,
            scratch: &self.scratch,
            fades: &self.fades,
            audit: None,
        }
    }

    fn gather(&self, world: &World, encoder: &mut CommandEncoder) {
        self.frame(world)
            .gather_with(encoder, &self.kernels.gather, Gather::Batched, None, None);
    }

    fn order(&self, world: &World, encoder: &mut CommandEncoder) {
        self.frame(world)
            .order_compact(encoder, &self.output, &self.kernels, Some(&self.bins));
    }
}

fn select(app: &mut App, main: bool) {
    let mut route = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Route>();
    for (_, raster) in &mut route.draws {
        raster.select_layers(main);
    }
}

#[test]
#[ignore = "supervised Vulkan surface references and profiling"]
fn outline_surface_trial() {
    let label = supervised_case();
    let scene = std::env::var("RWR_OUTLINE_CASE").unwrap();
    let size = match std::env::var("RWR_OUTLINE_HEIGHT").unwrap().as_str() {
        "387" => UVec2::new(513, 387),
        "600" => UVec2::new(800, 600),
        "1080" => UVec2::new(1920, 1080),
        "2160" if matches!(scene.as_str(), "near" | "far" | "pair" | "trio") => uhd::SIZE_4K,
        _ => panic!("unsupported size"),
    };
    let (mut app, colour) = fixture_view(&scene, size);
    supervision::admit(&mut app, &label).unwrap();
    if size == uhd::SIZE_4K {
        uhd::check_layout(&app, TILE, false);
    }
    // Frozen input. Measure both layer counts, reserve the larger demand
    // plus 10%, and never render the intentionally undersized pilot.
    let demand = [false, true].map(|main| {
        select(&mut app, main);
        let pilot = Surface::new(&app, 1);
        let world = app.sub_app(RenderApp).world();
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        pilot.gather(world, &mut encoder);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        count(world, pilot.scratch.pool.as_ref().unwrap())
    });
    let peak = demand[0].max(demand[1]);
    assert!(peak > 0);
    let mut surface = Surface::new(&app, peak + peak.div_ceil(10));
    let reference = Reference::new(app.sub_app(RenderApp).world().resource(), size, colour);
    let pool = surface.scratch.pool.as_ref().unwrap();
    eprintln!(
        "memory,{},{},{},{},{},{},{},{}",
        surface.layout.pages.len(),
        demand[0],
        demand[1],
        pool.bytes,
        pool.slots.size(),
        surface.bins.buffer.size(),
        surface.output.size(),
        surface.scratch.rects.size()
    );
    match std::env::var("RWR_OUTLINE_PASS").as_deref() {
        Ok("decision" | "decision-gpu" | "decision-serial") => {
            decision::run(&mut app, &surface, &reference);
        }
        Ok("audit") => audit::check(&mut app, &mut surface, &reference, &scene),
        Ok("gpu") => profile::measure(&mut app, &surface, &reference),
        Ok("contours") => contours::draw(&mut app, &surface),
        Ok("dilation" | "dilation-gpu" | "edges") => contours::dilation::run(&mut app, &surface),
        Ok("field" | "field-gpu") => contours::field::run(&mut app, &surface),
        Ok("glow" | "glow-gpu" | "glow-profile") => contours::field::glow::run(&mut app, &surface),
        Ok(
            "distance" | "effects" | "combined" | "mixed" | "compete" | "compete-gpu" | "probes"
            | "tiles" | "tiles-gpu" | "tiles-probes" | "relative" | "relative-gpu"
            | "relative-probes" | "fused" | "fused-gpu" | "fused-probes" | "reuse" | "reuse-gpu"
            | "reuse-probes" | "specialised" | "specialised-gpu" | "specialised-probes"
            | "schedule" | "schedule-gpu" | "schedule-probes" | "jump-profile" | "jump-share"
            | "blur-x" | "blur-y",
        ) => {
            competition::run(&mut app, &surface, &reference);
        }
        _ => panic!("unknown outline pass"),
    }
    driver::summary(&mut app, "outlines").unwrap();
}
