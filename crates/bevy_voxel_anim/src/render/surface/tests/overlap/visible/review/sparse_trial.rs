//! Supervised sparse storage trials. Keep image checks outside timings.
mod controls;
mod correctness;
mod integration;
mod motion;
mod outlines;
mod readback;
mod uhd;
use super::*;
pub(super) use crate::render::test_support::admission::SharedBudget;
use bevy::render::renderer::RenderQueue;
pub(super) use motion::Demand;

#[derive(Resource)]
pub(super) struct BeforeSort {
    pub(super) winners: Buffer,
}

fn read<T: bytemuck::Pod>(world: &World, source: &Buffer, size: u64) -> Vec<T> {
    readback::Reader::new(world, size).values(world, source, size)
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

// Count with an intentionally tiny pool and discard the rejected overlay.
// Only the four-byte reservation counter is read back.
fn required_tiles(app: &mut App, side: u32) -> u32 {
    let pilot = Fixed::with_storage(app, true, OutputLayout::Packed, Some((side, 1)));
    app.sub_app_mut(RenderApp).insert_resource(pilot);
    app.update();
    let pilot = take(app);
    let n = count(
        app.sub_app(RenderApp).world(),
        pilot.scratch.pool.as_ref().unwrap(),
    );
    assert!(n > 0);
    n
}

// Frozen scenes reserve 10% spare space outside the timed loop.
fn calibrate(app: &mut App, side: u32) -> u32 {
    let n = required_tiles(app, side);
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

fn capture(app: &mut App, camera: Entity, mut fixed: Fixed, compact: bool) -> Evidence {
    if compact {
        fixed.enable_compaction(app);
    }
    // Opaque white in all four samples of a skipped corner. Any unscissored
    // blend would leak this into the resolved image.
    let sentinel = [0x00, 0x3c].repeat(16);
    let skipped = fixed
        .scratch
        .dispatch
        .as_ref()
        .is_some_and(|region| region.pixels.min != UVec2::ZERO);
    if fixed.scan.listed() {
        // Poison every sample so stale gaps inside the scissor cannot pass
        // the dense overlay and resolved-image comparisons by accident.
        let output = &fixed.compositor.trial.output;
        let bytes = usize::try_from(output.size()).unwrap();
        app.sub_app(RenderApp)
            .world()
            .resource::<RenderQueue>()
            .write_buffer(output, 0, &sentinel.repeat(bytes / sentinel.len()));
    } else if skipped {
        app.sub_app(RenderApp)
            .world()
            .resource::<RenderQueue>()
            .write_buffer(&fixed.compositor.trial.output, 0, &sentinel);
    }
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let copy = device.create_buffer(&BufferDescriptor {
        label: Some("sparse owner comparison"),
        size: fixed.scratch.winners.size(),
        usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    app.sub_app_mut(RenderApp)
        .insert_resource(BeforeSort { winners: copy })
        .insert_resource(fixed);
    let image = screenshot(app, camera);
    let fixed = take(app);
    let render = app.sub_app_mut(RenderApp);
    let copy = render
        .world_mut()
        .remove_resource::<BeforeSort>()
        .unwrap()
        .winners;
    let world = render.world();
    check_pool(world, &fixed);
    let output = &fixed.compositor.trial.output;
    let mut overlay = read(world, output, output.size());
    if fixed.scan == Scan::Masked16 {
        let bins = fixed
            .scan
            .directory(world.resource(), &fixed.layout)
            .unwrap();
        let pixels = bins.materialise_gaps(fixed.layout.size, &mut overlay, Some(&sentinel));
        eprintln!("untouched_pixels,{pixels}");
    }
    if let Some(dispatch) = &fixed.scratch.dispatch {
        if skipped {
            assert_eq!(
                &overlay[..32],
                &sentinel,
                "skipped samples were overwritten"
            );
        }
        dispatch.materialise(fixed.layout.size, &mut overlay);
    }
    Evidence {
        image,
        overlay,
        winners: read(world, &copy, copy.size()),
        slots: fixed
            .scratch
            .pool
            .as_ref()
            .map_or_else(Vec::new, |pool| read(world, &pool.slots, pool.slots.size())),
        layout: fixed.layout,
    }
}

fn verify(dense: &Evidence, tiled: &Evidence, side: u32) {
    identical(&dense.image, &tiled.image);
    verify_samples(dense, tiled, side);
}

// The atomic slot order is arbitrary. Reconstruct the dense location by
// instance, pixel and MSAA lane and compare the original hardware results.
fn verify_samples(dense: &Evidence, tiled: &Evidence, side: u32) {
    identical(&dense.overlay, &tiled.overlay);
    if tiled.slots.is_empty() {
        // A dense retry keeps the original order. Empty samples only define depth.
        assert_eq!(dense.layout.words, tiled.layout.words);
        audit::compare_winners(&dense.winners, &tiled.winners);
        return;
    }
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

// Keep each image under the supervisor's fresh output directory. Packed
// overlays have the same address space even when tile IDs differ.
impl Evidence {
    fn save(&self, name: &str) {
        let dir = std::path::PathBuf::from(std::env::var_os("RWR_GPU_GUARD").unwrap()).join(name);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("resolved.rgba"), &self.image).unwrap();
        std::fs::write(dir.join("overlay.bits"), &self.overlay).unwrap();
    }
}

#[derive(Debug, PartialEq)]
enum Subject {
    Standard(Scene),
    Overlap,
}

// One size and tile width per process. Never fall through to the historical
// 1080p/4K matrix when a case is missing or misspelled.
fn parity_case(label: &str) -> Option<(Subject, UVec2, u32)> {
    let [name, width, height, tile] = label.split(',').collect::<Vec<_>>().try_into().ok()?;
    let (subject, side) = if (name, tile) == ("overlap", "8") {
        (Subject::Overlap, 8)
    } else {
        let (scene, side) = scene_storage(name, tile)?;
        (Subject::Standard(scene), side?)
    };
    Some((subject, bounded_size(width, height)?, side))
}

#[test]
fn parity_requires_one_bounded_view() {
    assert_eq!(
        parity_case("overlap,513,387,8"),
        Some((Subject::Overlap, UVec2::new(513, 387), 8))
    );
    assert!(parity_case("full,512,512,4").is_some());
    for case in [
        "",
        "all,512,512,8",
        "single,256,256,4",
        "full,3840,2160,8",
        "single,256,256,8,3,8",
        "full,0,512,8",
    ] {
        assert_eq!(parity_case(case), None);
    }
}

#[test]
#[ignore = "requires supervision, High, vanilla assets and a linear camera"]
fn sparse_surfaces_match_hardware() {
    let label = supervised_case();
    let (subject, size, tile) = parity_case(&label).expect("use --case scene,width,height,8|4");
    let (mut app, camera, scan) = match subject {
        Subject::Standard(grid) => {
            let (app, camera, _) = scene(Path::Trial, false, grid);
            (app, camera, scene_scan(grid))
        }
        Subject::Overlap => {
            let (app, camera) = output::overlapping_cowboys();
            (app, camera, Scan::Full)
        }
    };
    resize_view(&mut app, camera, size);
    supervision::admit(&mut app, &label).unwrap();
    let control = fixture(&app, scan, None);
    let status = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap();
    assert_eq!(status.submitted(), 0, "draws escaped the atlas");
    assert_eq!(control.draws.len(), status.expected);
    if subject == Subject::Overlap {
        assert_eq!(control.layout.pages.len(), 2);
    }
    let reference = capture(&mut app, camera, control, false);
    assert_eq!(reference.image.len(), size.element_product() as usize * 4);
    assert!(
        reference
            .image
            .chunks_exact(4)
            .any(|pixel| pixel != [0, 255, 0, 255]),
        "only background"
    );
    assert!(
        reference.overlay.iter().any(|&byte| byte != 0),
        "empty overlay"
    );
    reference.save("reference");

    // First isolate any depth or visibility masks left by a preceding page.
    let dense = fixture(&app, scan, None);
    let dense = capture(&mut app, camera, dense, true);
    dense.save("dense");
    identical(&reference.image, &dense.image);
    identical(&reference.overlay, &dense.overlay);
    assert_eq!(reference.layout.words, dense.layout.words);
    audit::compare_winners(&reference.winners, &dense.winners);
    drop(dense);

    let capacity = calibrate(&mut app, tile);
    let tiled = fixture(&app, scan, Some((tile, capacity)));
    let tiled = capture(&mut app, camera, tiled, true);
    tiled.save("sparse");
    verify(&reference, &tiled, tile);
    eprintln!(
        "parity,{label},lanes={},pages={}",
        reference.winners.len(),
        reference.layout.pages.len()
    );
    driver::summary(&mut app, &label).unwrap();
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
        let capacity = calibrate(&mut app, side);
        let mut dense = fixture(&app, Scan::Full, None);
        let mut tiled = fixture(&app, Scan::Full, Some((side, capacity)));
        // Two coincident opaque arms of different colours and a zero-alpha
        // surface. Reversing atlas order must preserve the original tie.
        for f in [&mut dense, &mut tiled] {
            f.fades.fill(SurfaceFade::Uniform(1.));
            f.fades[1] = SurfaceFade::Uniform(0.);
        }
        tiled.layout.pages.reverse();
        let reference = capture(&mut app, camera, dense, true);
        let candidate = capture(&mut app, camera, tiled, true);
        verify(&reference, &candidate, side);
    }
}

fn bounded_size(width: &str, height: &str) -> Option<UVec2> {
    let size = UVec2::new(width.parse().ok()?, height.parse().ok()?);
    ((1..=1920).contains(&size.x) && (1..=1080).contains(&size.y)).then_some(size)
}

fn scene_storage(name: &str, storage: &str) -> Option<(Scene, Option<u32>)> {
    let scene = match name {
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
    Some((scene, tile))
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
        let (scene, tile) = scene_storage(scene, storage)?;
        let size = bounded_size(width, height)?;
        let warmup = warmup.parse().ok()?;
        let samples = samples.parse().ok()?;
        if !(1..=60).contains(&warmup) || !(1..=SAMPLES).contains(&samples) {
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
        "full,3840,2160,dense,3,8",
        "full,3840,2160,8,3,8",
        "single,256,256,dense,0,8",
        "single,256,256,dense,3,0",
        "single,256,256,dense,61,8",
        "single,256,256,dense,3,121",
    ] {
        assert!(Case::parse(label).is_none(), "{label}");
    }
}

fn memory_readings(app: &mut App, phase: &str) {
    let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
    let bytes = device
        .wgpu_device()
        .generate_allocator_report()
        .map(|r| r.total_allocated_bytes);
    eprintln!("allocator_bytes,{phase},{bytes:?}");
    supervision::boundary(app, phase).unwrap();
}

fn supervised_case() -> String {
    assert!(
        std::env::var_os("RWR_GPU_GUARD").is_some(),
        "launch via tools/gpu-benchmark/supervise.py"
    );
    assert!(std::env::var_os("RWR_CAMERA_HDR").is_some());
    std::env::var("RWR_GPU_CASE").expect("missing supervisor case")
}

fn scene_scan(grid: Scene) -> Scan {
    if grid == Scene::Full {
        Scan::Tile16
    } else {
        Scan::Full
    }
}

// Untimed sizing evidence only. Freeze each pose through extraction and the
// counter pass, so a camera cut cannot mix two views in one measurement.
#[test]
#[ignore = "requires supervision, High, vanilla assets and a linear camera"]
fn surface_tile_demand() {
    visit_poses(|app, _, _, tile| required_tiles(app, tile));
}

fn visit_poses(mut measure: impl FnMut(&mut App, Entity, Scene, u32) -> u32) {
    use crate::components::{AnimationPlayer, AnimationSet};
    use bevy_rwr_assets::VoxelAnimationAsset;

    let label = supervised_case();
    let (Subject::Standard(grid), size, tile) = parity_case(&label).unwrap() else {
        panic!("use single, partial or full");
    };
    let (mut app, camera, _) = scene(Path::Trial, false, grid);
    resize_view(&mut app, camera, size);
    supervision::admit(&mut app, &label).unwrap();
    let distance = app.world().get::<Transform>(camera).unwrap().translation.z;
    let mut players = app
        .world_mut()
        .query::<(&AnimationSet, &mut AnimationPlayer)>();
    let library = players.iter(app.world()).next().unwrap().0;
    let clips = app
        .world()
        .resource::<Assets<VoxelAnimationAsset>>()
        .get(&library.0)
        .unwrap();
    let duration = clips.clips[clips.name_to_index["running"]].end_time;
    assert!(duration.is_finite() && duration > 0.);

    // One cycle at the original distance, then repeat the opening pose at
    // two distances and return home to check for stale camera or pose data.
    let poses = (0_u8..12)
        .map(|i| (i, 1.))
        .chain([(0, 0.75), (0, 1.25), (0, 1.)]);
    let mut first = None;
    let mut last = 0;
    for (phase, scale) in poses {
        let z = distance * scale;
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation
            .z = z;
        for (_, mut player) in players.iter_mut(app.world_mut()) {
            assert!(!player.playing && player.clip_name == "running");
            player.time = duration * f32::from(phase) / 12.;
        }
        app.update();
        // Extract publishes the preceding frame's report. Read it after
        // the counter pass so it describes this pose, including camera cuts.
        last = measure(&mut app, camera, grid, tile);
        let status = app
            .world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .unwrap();
        let draws = app
            .sub_app(RenderApp)
            .world()
            .resource::<Route>()
            .draws
            .len();
        assert!(draws > 0 && status.submitted() == 0 && draws == status.expected);
        first.get_or_insert(last);
        eprintln!("demand,{label},{phase},{z},{draws},{last}");
    }
    assert_eq!(first, Some(last), "tile demand changed on return");
    driver::summary(&mut app, &label).unwrap();
}

#[test]
#[ignore = "fixed release timings with installed vanilla content and idle GPU"]
fn sparse_surface_cost() {
    let label = supervised_case();
    let case = Case::parse(&label).expect("use --case scene,width,height,dense|8|4,warmup,samples");
    let profile = std::env::var_os("RWR_SURFACE_GPU").is_some();
    run_cost(&label, &case, profile);
}

// Plan 36: keep the interrupted workload separate from the ordinary 1080p
// selectors. The supervisor also checks the actual adapter before admission.
#[test]
#[ignore = "one supervised Vulkan 4K profiling pilot on an idle GPU"]
fn dense_4k_gpu_pilot() {
    let label = supervised_case();
    assert_eq!(label, "full,3840,2160,dense,3,8");
    assert_eq!(std::env::var("WGPU_BACKEND").as_deref(), Ok("vulkan"));
    assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
    let case = Case {
        scene: Scene::Full,
        size: UVec2::new(3840, 2160),
        tile: None,
        warmup: 3,
        samples: 8,
    };
    run_cost(&label, &case, true);
}

fn run_cost(label: &str, case: &Case, profile: bool) {
    let (mut app, camera, expected) = scene(Path::Trial, profile, case.scene);
    let adapter = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderAdapterInfo>();
    eprintln!(
        "adapter,{}, {:?},profile={profile}",
        adapter.name, adapter.backend
    );
    let scan = scene_scan(case.scene);
    resize_view(&mut app, camera, case.size);
    supervision::admit_timing(&mut app, label).unwrap();
    let tiles = case.tile.map(|side| (side, calibrate(&mut app, side)));
    // Preserve the original dense versus sparse cost comparison.
    let mut fixed = fixture(&app, scan, tiles);
    fixed.enable_compaction(&app);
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
    driver::summary(&mut app, "warmup").unwrap();
    memory_readings(&mut app, "before");
    if profile {
        gpu(&mut app, label, Path::Trial, case.samples);
    } else {
        serial_latency(&mut app, label, case.samples);
        driver::summary(&mut app, label).unwrap();
    }
    memory_readings(&mut app, "after");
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
