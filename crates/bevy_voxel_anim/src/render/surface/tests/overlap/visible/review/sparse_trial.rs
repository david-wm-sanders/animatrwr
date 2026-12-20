//! Fixed-scene sparse storage trial. All counter readback is outside timings.
use super::*;
use bevy::render::renderer::RenderQueue;

#[derive(Resource)]
pub(super) struct BeforeSort(pub Buffer);

fn read<T: bytemuck::Pod>(world: &World, source: &Buffer, size: u64) -> Vec<T> {
    let device = world.resource::<RenderDevice>();
    let staging = device.create_buffer(&BufferDescriptor {
        label: Some("sparse trial readback"),
        size,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(source, 0, &staging, 0, size);
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device
        .poll(driver::readback_wait())
        .expect("sparse readback timed out");
    let data = staging.slice(..).get_mapped_range().unwrap();
    bytemuck::cast_slice(&data).to_vec()
}

fn count(world: &World, pool: &sparse::Pool) -> u32 {
    read::<u32>(world, &pool.slots, 4)[0]
}

fn take(app: &mut App) -> Fixed {
    app.sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<Fixed>()
        .unwrap()
}

// These scenes are frozen. Count with an intentionally tiny pool, discard
// the rejected overlay, then reserve 10% spare space outside the timed loop.
// Never infer the capacity of a moving scene from this calibration.
fn calibrate(app: &mut App, side: u32) -> u32 {
    let pilot = Fixed::with_storage(app, true, OutputLayout::Packed, Some((side, 1)));
    app.sub_app_mut(RenderApp).insert_resource(pilot);
    app.update();
    let pilot = take(app);
    let n = count(
        app.sub_app(RenderApp).world(),
        pilot.scratch.pool.as_ref().unwrap(),
    );
    assert!(n > 0);
    n.checked_add(n.div_ceil(10)).unwrap()
}

fn fixture(app: &App, scan: Scan, tiles: Option<(u32, u32)>) -> Fixed {
    let mut fixed = Fixed::with_storage(app, true, OutputLayout::Packed, tiles);
    fixed.gather = Gather::Batched;
    fixed.scan = scan;
    if scan != Scan::Full {
        scan.directory(app.sub_app(RenderApp).world().resource(), &fixed.layout)
            .expect("candidate directory must fit");
    }
    fixed
}

fn check_pool(world: &World, fixed: &Fixed) {
    let Some(pool) = &fixed.scratch.pool else {
        return;
    };
    let used = count(world, pool);
    assert!(
        used > 0 && used <= pool.capacity,
        "unsupported tile budget: {used} required, {} reserved",
        pool.capacity
    );
    eprintln!(
        "pool,{},{used},{},{},{},{}",
        pool.side,
        pool.capacity,
        pool.bytes,
        pool.slots.size(),
        fixed.layout.bytes
    );
}

type Winner = [u32; 4];

struct Evidence {
    image: Vec<u8>,
    overlay: Vec<u8>,
    winners: Vec<Winner>,
    slots: Vec<u32>,
    layout: Layout,
}

fn capture(app: &mut App, camera: Entity, fixed: Fixed) -> Evidence {
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let copy = device.create_buffer(&BufferDescriptor {
        label: Some("sparse owner comparison"),
        size: fixed.scratch.winners.size(),
        usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    app.sub_app_mut(RenderApp)
        .insert_resource(BeforeSort(copy))
        .insert_resource(fixed);
    let image = screenshot(app, camera);
    let fixed = take(app);
    let render = app.sub_app_mut(RenderApp);
    let copy = render
        .world_mut()
        .remove_resource::<BeforeSort>()
        .unwrap()
        .0;
    let world = render.world();
    check_pool(world, &fixed);
    let output = &fixed.compositor.trial.output;
    Evidence {
        image,
        overlay: read(world, output, output.size()),
        winners: read(world, &copy, copy.size()),
        slots: fixed
            .scratch
            .pool
            .as_ref()
            .map_or_else(Vec::new, |pool| read(world, &pool.slots, pool.slots.size())),
        layout: fixed.layout,
    }
}

// The atomic slot order is arbitrary. Reconstruct the dense location by
// instance, pixel and MSAA lane and compare the original hardware results.
fn verify(dense: &Evidence, tiled: &Evidence, side: u32) {
    identical(&dense.overlay, &tiled.overlay);
    identical(&dense.image, &tiled.image);
    let occupied = tiled.slots[0];
    let mut ids = tiled.slots[1..]
        .iter()
        .copied()
        .filter(|&i| i != u32::MAX)
        .collect::<Vec<_>>();
    ids.sort_unstable();
    assert!(ids.into_iter().eq(0..occupied));
    assert_eq!(
        u64::from(occupied),
        audit::tiles(&dense.layout, &dense.winners, side).occupied
    );
    assert_eq!(dense.layout.words.len(), tiled.layout.words.len());
    for (a, b) in dense.layout.words.iter().zip(&tiled.layout.words) {
        assert_eq!(a[..7], b[..7]);
        let [x0, y0, x1, y1, _, _, base, first] = *b;
        let cols = sparse::extent(*b, side).x;
        for y in y0..y1 {
            for x in x0..x1 {
                let tile = first + (y / side - y0 / side) * cols + (x / side - x0 / side);
                let slot = tiled.slots[tile as usize];
                let index = base + 4 * ((y - y0) * (x1 - x0) + x - x0);
                for lane in 0..4 {
                    let expected = dense.winners[(index + lane) as usize];
                    if slot == u32::MAX {
                        assert_eq!(expected[0], (-1_f32).to_bits());
                    } else {
                        let offset = 4 * ((slot * side + y % side) * side + x % side) + lane;
                        let actual = tiled.winners[offset as usize];
                        assert_eq!(expected[0], actual[0]);
                        if expected[0] != (-1_f32).to_bits() {
                            assert_eq!(expected, actual);
                        }
                    }
                }
            }
        }
    }
}

fn check_view(app: &mut App, camera: Entity, scan: Scan, side: u32, ties: bool) {
    let capacity = calibrate(app, side);
    let mut dense = fixture(app, scan, None);
    let mut tiled = fixture(app, scan, Some((side, capacity)));
    if ties {
        // Two coincident opaque arms of different colours and a zero-alpha
        // surface. Reversing atlas order must preserve the original tie.
        for f in [&mut dense, &mut tiled] {
            f.fades.fill(SurfaceFade::Uniform(1.));
            f.fades[1] = SurfaceFade::Uniform(0.);
        }
        tiled.layout.pages.reverse();
    }
    let reference = capture(app, camera, dense);
    let candidate = capture(app, camera, tiled);
    verify(&reference, &candidate, side);
}

#[test]
#[ignore = "requires High, vanilla assets, a linear camera and 4K scratch capacity"]
fn sparse_surfaces_match_hardware() {
    assert!(std::env::var_os("RWR_CAMERA_HDR").is_some());
    for grid in [Scene::Single, Scene::Partial, Scene::Full] {
        let (mut app, camera, _) = scene(Path::Trial, false, grid);
        let scan = if grid == Scene::Full {
            Scan::Tile16
        } else {
            Scan::Full
        };
        for size in [UVec2::new(1920, 1080), UVec2::new(3840, 2160)] {
            resize_view(&mut app, camera, size);
            check_view(&mut app, camera, scan, 8, false);
            if grid == Scene::Full {
                check_view(&mut app, camera, scan, 4, false);
            }
        }
    }
    let (mut app, camera) = output::overlapping_cowboys();
    resize_view(&mut app, camera, UVec2::new(513, 387));
    check_view(&mut app, camera, Scan::Full, 8, false);
}

#[test]
#[ignore = "requires High and a 4x MSAA graphics adapter"]
fn sparse_ties_survive_reversed_pages() {
    let mut app = setup(Path::Trial, false);
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    for colour in [LinearRgba::RED, LinearRgba::GREEN, LinearRgba::BLUE] {
        let mut arm = crate::plugin_tests::arm();
        for point in &mut arm.points {
            point.color = colour;
        }
        let model = app.world_mut().resource_mut::<Assets<_>>().add(arm);
        owners::spawn(&mut app, model, clips.clone(), "swing", 0.);
    }
    ready(&mut app, Path::Trial, camera, 3);
    for side in [8, 4] {
        check_view(&mut app, camera, Scan::Full, side, true);
    }
}

// Each process owns exactly one case. Never default to a series or 4K.
#[derive(Debug, PartialEq)]
struct Case {
    scene: Scene,
    size: UVec2,
    tile: Option<u32>,
    warmup: u32,
    samples: usize,
}

impl Case {
    fn parse(label: &str) -> Option<Self> {
        let [scene, width, height, storage, warmup, samples] =
            label.split(',').collect::<Vec<_>>().try_into().ok()?;
        let scene = match scene {
            "single" => Scene::Single,
            "partial" => Scene::Partial,
            "full" => Scene::Full,
            _ => return None,
        };
        let tile = match storage {
            "dense" => None,
            "8" => Some(8),
            "4" if scene == Scene::Full => Some(4),
            _ => return None,
        };
        let size = UVec2::new(width.parse().ok()?, height.parse().ok()?);
        let warmup = warmup.parse().ok()?;
        let samples = samples.parse().ok()?;
        if !(1..=1920).contains(&size.x)
            || !(1..=1080).contains(&size.y)
            || !(1..=60).contains(&warmup)
            || !(1..=SAMPLES).contains(&samples)
        {
            return None;
        }
        Some(Self {
            scene,
            size,
            tile,
            warmup,
            samples,
        })
    }
}

#[test]
fn one_explicit_surface_case() {
    assert_eq!(
        Case::parse("single,256,256,dense,3,8"),
        Some(Case {
            scene: Scene::Single,
            size: UVec2::splat(256),
            tile: None,
            warmup: 3,
            samples: 8,
        })
    );
    assert_eq!(
        Case::parse("full,1920,1080,4,60,120").unwrap().tile,
        Some(4)
    );
    assert_eq!(Case::parse("partial,512,512,8,1,1").unwrap().tile, Some(8));
}

#[test]
fn reject_unbounded_or_invalid_cases() {
    for label in [
        "",
        "single,256,256,dense",
        "all,256,256,dense,3,8",
        "single,256,256,4,3,8",
        "single,256,256,dense,3,8,full",
        "single,0,256,dense,3,8",
        "full,3840,2160,8,3,8",
        "single,256,256,dense,0,8",
        "single,256,256,dense,3,0",
        "single,256,256,dense,61,8",
        "single,256,256,dense,3,121",
    ] {
        assert!(Case::parse(label).is_none(), "{label}");
    }
}

fn allocation(app: &App, phase: &str) {
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let bytes = device
        .wgpu_device()
        .generate_allocator_report()
        .map(|r| r.total_allocated_bytes);
    eprintln!("allocator_bytes,{phase},{bytes:?}");
}

#[test]
#[ignore = "fixed release timings with installed vanilla content and idle GPU"]
fn sparse_surface_cost() {
    assert!(
        std::env::var_os("RWR_GPU_GUARD").is_some(),
        "launch via tools/gpu-benchmark/supervise.py"
    );
    let label = std::env::var("RWR_GPU_CASE").expect("missing supervisor case");
    let case = Case::parse(&label).expect("use --case scene,width,height,dense|8|4,warmup,samples");
    assert!(std::env::var_os("RWR_CAMERA_HDR").is_some());
    let profile = std::env::var_os("RWR_SURFACE_GPU").is_some();
    let (mut app, camera, expected) = scene(Path::Trial, profile, case.scene);
    let adapter = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderAdapterInfo>();
    eprintln!(
        "adapter,{}, {:?},profile={profile}",
        adapter.name, adapter.backend
    );
    let scan = if case.scene == Scene::Full {
        Scan::Tile16
    } else {
        Scan::Full
    };
    resize_view(&mut app, camera, case.size);
    supervision::admit(&mut app, &label);
    let tiles = case.tile.map(|side| (side, calibrate(&mut app, side)));
    let fixed = fixture(&app, scan, tiles);
    let status = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap();
    assert_eq!(status.submitted(), 0, "draws escaped the atlas");
    assert!(!fixed.draws.is_empty());
    assert_eq!(fixed.draws.len(), status.expected);
    // Grid visibility can change with the aspect ratio.
    if case.scene == Scene::Single {
        assert_eq!(fixed.draws.len(), expected);
    }
    app.sub_app_mut(RenderApp).insert_resource(fixed);
    let setup = driver::completed(&app);
    for _ in 0..case.warmup {
        app.update();
    }
    assert_eq!(driver::completed(&app), setup + case.warmup);
    let world = app.sub_app(RenderApp).world();
    check_pool(world, world.resource::<Fixed>());
    driver::summary(&mut app, "warmup");
    allocation(&app, "before");
    if profile {
        gpu(&mut app, &label, Path::Trial, case.samples);
    } else {
        serial_latency(&mut app, &label, case.samples);
        driver::summary(&mut app, &label);
    }
    allocation(&app, "after");
    let fixed = take(&mut app);
    check_pool(app.sub_app(RenderApp).world(), &fixed);
}

#[test]
#[ignore = "requires High and vanilla assets"]
fn sparse_pool_overflow() {
    let (mut app, camera) = output::overlapping_cowboys();
    resize_view(&mut app, camera, UVec2::new(257, 193));
    let fixed = Fixed::with_storage(&app, true, OutputLayout::Packed, Some((8, 1)));
    app.sub_app_mut(RenderApp).insert_resource(fixed);
    app.update();
    let render = app.sub_app_mut(RenderApp);
    let fixed = render.world_mut().remove_resource::<Fixed>().unwrap();
    let needed = count(render.world(), fixed.scratch.pool.as_ref().unwrap());
    assert!(needed > 1);
    let output = &fixed.compositor.trial.output;
    assert!(
        read::<u32>(render.world(), output, output.size())
            .iter()
            .all(|w| *w == 0)
    );
    let dense = Fixed::with_storage(&app, true, OutputLayout::Packed, None);
    app.sub_app_mut(RenderApp).insert_resource(dense);
    let image = screenshot(&mut app, camera);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<Fixed>();
    let retry = Fixed::with_storage(&app, true, OutputLayout::Packed, Some((8, needed)));
    app.sub_app_mut(RenderApp).insert_resource(retry);
    identical(&image, &screenshot(&mut app, camera));
    let world = app.sub_app(RenderApp).world();
    assert_eq!(
        count(
            world,
            world.resource::<Fixed>().scratch.pool.as_ref().unwrap()
        ),
        needed
    );
}
