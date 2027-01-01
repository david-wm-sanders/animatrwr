//! Plan 47. One serial workload per process. Keep wall timing, encoder
//! instrumentation and the CPU census of saved winners in separate runs.
use super::*;
use bevy_msaa_oit::experimental::{BatchObserver, BatchPoint};
use gpu_benchmark::supervision;
use std::{
    sync::atomic::{AtomicU32, AtomicU64},
    time::Instant,
};

const SAMPLES: usize = 12;
const ACTORS: usize = 10;

pub(in crate::render::raster::fades) struct Trace {
    sets: Vec<wgpu::QuerySet>,
    next: AtomicU32,
    recording: AtomicU64,
}

impl Trace {
    fn install(app: &mut App, mixed: bool) -> Arc<Self> {
        let render = app.sub_app_mut(RenderApp).world_mut();
        let gpu = render.resource::<RenderDevice>().wgpu_device();
        assert!(
            gpu.features()
                .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        );
        let trace = Arc::new(Self {
            // A glass pane can require hundreds of separately resolved
            // batches. Chain query sets without draining between frames.
            sets: (0..if mixed { SAMPLES + 1 } else { 1 })
                .map(|_| {
                    gpu.create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some("Fade copies and ordering"),
                        ty: wgpu::QueryType::Timestamp,
                        count: 2048,
                    })
                })
                .collect(),
            next: AtomicU32::new(0),
            recording: AtomicU64::new(0),
        });
        render.resource_mut::<Pool>().trace = Some(trace.clone());
        render.insert_resource(BatchObserver(|world, encoder, point| {
            if matches!(point, BatchPoint::Resolve | BatchPoint::Resolved) {
                world
                    .resource::<Pool>()
                    .trace
                    .as_ref()
                    .unwrap()
                    .stamp(encoder);
            }
        }));
        trace
    }

    pub(in crate::render::raster::fades) fn stamp(&self, encoder: &mut CommandEncoder) {
        let index = self.next.fetch_add(1, Relaxed);
        let capacity = self.sets[0].count();
        encoder.write_timestamp(&self.sets[(index / capacity) as usize], index % capacity);
    }

    pub(in crate::render::raster::fades) fn begin_copy(
        &self,
        encoder: &mut CommandEncoder,
    ) -> Instant {
        self.stamp(encoder);
        Instant::now()
    }

    pub(in crate::render::raster::fades) fn end_copy(
        &self,
        encoder: &mut CommandEncoder,
        start: Instant,
    ) {
        let ns = u64::try_from(start.elapsed().as_nanos()).unwrap();
        self.stamp(encoder);
        self.recording.fetch_add(ns, Relaxed);
    }

    // Pairs for the copies precede one standalone pass or all mixed resolves.
    fn report(&self, app: &App, copies: usize, per_frame: u32, mut cpu: [u64; SAMPLES]) {
        let render = app.sub_app(RenderApp).world();
        let device = render.resource::<RenderDevice>();
        let queue = render.resource::<RenderQueue>();
        let count = self.next.load(Relaxed);
        let size = u64::from(count) * 8;
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("Fade timestamps"),
            size,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&default());
        let mut first = 0;
        for set in &self.sets {
            let len = set.count().min(count - first);
            encoder.resolve_query_set(set, 0..len, &buffer, u64::from(first) * 8);
            first += len;
            if first == count {
                break;
            }
        }
        assert_eq!(first, count);
        queue.submit([encoder.finish()]);
        let raw = crate::point_pool::tests::read_range_on(device, queue, &buffer, 0, size);
        let stamps: &[[u64; 2]] = bytemuck::cast_slice(&raw);
        let pairs = usize::try_from(per_frame / 2).unwrap();
        assert!(pairs > copies && stamps.len() == pairs * SAMPLES);
        let mut copy = [0; SAMPLES];
        let mut order = [0; SAMPLES];
        for (i, frame) in stamps.chunks_exact(pairs).enumerate() {
            for (j, &[start, end]) in frame.iter().enumerate() {
                let dest = if j < copies { &mut copy } else { &mut order };
                dest[i] += end.checked_sub(start).unwrap();
            }
        }
        let median = |values: &mut [u64; SAMPLES]| {
            values.sort_unstable();
            f64::from(u32::try_from(values[5] + values[6]).unwrap()) / 2e6
        };
        let period = f64::from(queue.get_timestamp_period());
        eprintln!(
            "split,{:.6},{:.6},{:.6},{}",
            median(&mut cpu),
            median(&mut copy) * period,
            median(&mut order) * period,
            pairs - copies
        );
    }
}

// Reconstruct logical shader visits, excluding helper invocations. The
// ten-actor fixture puts every opaque actor behind the private surfaces.
fn census(app: &App, cam: Entity, size: UVec2) {
    let p = pages(app, cam).unwrap();
    let hits = read_hits(app, p);
    let mut depths = vec![0u8; (size.element_product() * 4) as usize];
    let mut commands = 0u32;
    for (rect, strip) in p.bounds.iter().zip(&p.strips) {
        if p.copy_reference {
            commands += strip.reference.rows;
        }
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let slot = ((y / 8 * size.x.div_ceil(8) + x / 8) * 64 + y % 8 * 8 + x % 8) * 4;
                let hit = saved_slot(strip, slot as usize).unwrap();
                let pixel = ((y * size.x + x) * 4) as usize;
                for lane in 0..4 {
                    depths[pixel + lane] += u8::from(hits[hit + lane][1] != 0);
                }
            }
        }
    }
    let mut pixels = 0;
    let mut visits = 0;
    let mut regional = 0;
    let mut overflow = 0;
    for &Scissor { rect: region, mask } in &p.regions {
        let area = region.width() * region.height();
        let members = p
            .bounds
            .iter()
            .filter(|r| !r.intersect(region).is_empty())
            .count();
        if mask != 0 {
            assert_eq!(mask.count_ones() as usize, members);
        }
        let mut deep = 0u32;
        if p.strips.len() > 8 {
            for y in region.min.y..region.max.y {
                let start = ((y * size.x + region.min.x) * 4) as usize;
                let row = &depths[start..start + region.width() as usize * 4];
                deep += u32::try_from(row.iter().filter(|&&d| d > 8).count()).unwrap();
            }
        }
        // Nine hits trigger the initial scan and two eight-key replay rounds.
        let scans = (4 * area + 2 * deep) as usize;
        pixels += area;
        overflow += deep;
        visits += scans * p.strips.len();
        regional += scans * members;
    }
    let covered = depths.iter().filter(|&&n| n > 0).count();
    let overlapping = depths.iter().filter(|&&n| n > 1).count();
    assert!(covered > 0 && covered <= 4 * pixels as usize);
    assert_eq!(overflow as usize, depths.iter().filter(|&&n| n > 8).count());
    eprintln!(
        "census,{commands},{},{pixels},{},{covered},{overlapping},{overflow},{visits},{regional}",
        p.hits.size() / 2048,
        p.regions.len()
    );
}

fn arrange(app: &mut App, cam: Entity, layout: &str, count: usize, glass: bool) {
    if let Projection::Perspective(p) = &mut *app.world_mut().get_mut::<Projection>(cam).unwrap() {
        p.fov = 60_f32.to_radians();
    }
    app.world_mut()
        .entity_mut(cam)
        .insert(VoxelCameraFadeRange::default());
    let actors = capacity::crowd(app, ACTORS);
    update_until(app, |app| {
        actors
            .iter()
            .all(|id| app.world().get::<VoxelModelRef>(*id).is_some())
    });
    let centre = app.world().get::<Transform>(actors[0]).unwrap().translation;
    let spacing = match layout {
        "dense" => Vec2::ZERO,
        "partial" => Vec2::new(14., 24.),
        "spread" => Vec2::new(110., 68.),
        _ => panic!("unknown layout"),
    };
    for (i, actor) in actors.into_iter().enumerate() {
        if i < 2 && std::env::var_os("RWR_PAIR_GLOW").is_some() {
            app.world_mut()
                .entity_mut(actor)
                .insert(crate::VoxelSelectionGlow::default());
        }
        let n = u16::try_from(i).unwrap();
        let offset = if i < count {
            let grid = match count {
                1 => Vec2::ZERO,
                2 => Vec2::new(f32::from(n) - 0.5, 0.),
                9 => Vec2::new(f32::from(n % 3), f32::from(n / 3)) - Vec2::ONE,
                _ => panic!("unknown actor count"),
            };
            (grid * spacing).extend(-95.)
        } else {
            Vec3::new(
                if glass { 125. } else { 255. },
                f32::from(n) * 12. - 60.,
                -230.,
            )
        };
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation = centre + offset;
    }
    if glass {
        let pane = panel(
            app,
            Vec3::Z * -94.,
            Color::linear_rgba(1., 0., 0., 0.5),
            true,
        );
        app.world_mut().entity_mut(pane).insert(MsaaOitParticipant);
    }
    for _ in 0..20 {
        app.update();
    }
}

fn verify(app: &App, cam: Entity, count: usize, mixed: bool) -> u64 {
    let status = app.world().resource::<VoxelRenderStatus>();
    assert_eq!(
        pages(app, cam).map(|p| p.strips.len()),
        (count > 1).then_some(count)
    );
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        mixed.then_some(Ok(()))
    );
    if let Some(r) = status.raster(cam) {
        assert!(
            r.matches_request() && r.expected == ACTORS && r.partial == count,
            "{r:?}"
        );
        r.frame
    } else {
        let r = status.view(cam).unwrap();
        assert!(
            status.standard(cam)
                && r.submitted() == ACTORS
                && r.compute as usize == count
                && r.compacted == r.indirect
                && r.vertex == 0,
            "{r:?}"
        );
        r.frame
    }
}

#[test]
#[ignore = "Supervised Plan 47 copy and ordering profile, one fixed layout per process"]
fn costs() {
    let label = std::env::var("RWR_GPU_CASE").unwrap();
    let [mode, height, layout, n, phase] = label.split('-').collect::<Vec<_>>().try_into().unwrap();
    assert_eq!(mode, std::env::var("RWR_VIEW_PROFILE").unwrap());
    let count = n.parse().unwrap();
    let mixed = height == "glass";
    let size = match height {
        "glass" => UVec2::splat(SIZE),
        "1080" => UVec2::new(1920, 1080),
        "2160" => UVec2::new(3840, 2160),
        _ => panic!("unknown extent"),
    };
    let mut app = capacity::setup();
    let reference = std::env::var_os("RWR_COPY_REFERENCE").is_some();
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Pool>()
        .copy_reference = reference;
    let copies = if reference && (mixed || count > 1) {
        count
    } else {
        0
    };
    supervision::admit(&mut app, "actors").unwrap();
    let cam = capacity::camera(&mut app, 0, size);
    arrange(&mut app, cam, layout, count, mixed);
    supervision::admit(&mut app, "enter").unwrap();
    app.world_mut()
        .entity_mut(cam)
        .insert(VoxelCameraFadeRange::new(0., 275.).unwrap());
    wait(&mut app, cam, count, mixed);
    for _ in 0..30 {
        app.update();
    }
    if let Some(p) = pages(&app, cam) {
        let subsets = p.regions.iter().filter(|s| s.mask != 0).count();
        assert_eq!(subsets > 0, !mixed && count > 2 && layout != "dense");
        eprintln!("regions={} subsets={subsets}", p.regions.len());
    }
    let mut frame = verify(&app, cam, count, mixed);
    if std::env::var_os("RWR_PAIR_GLOW").is_some() {
        assert!(pages(&app, cam).unwrap().paired_glow.load(Relaxed));
    }
    let trace = (phase == "split").then(|| Trace::install(&mut app, mixed));
    supervision::admit_timing(&mut app, &label).unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let start = gpu_benchmark::completed(&app);
    let mut cpu = [0; SAMPLES];
    let mut times = [0.; 121];
    let mut per_frame = 0;
    let iterations = match phase {
        "wall" => times.len(),
        "split" => SAMPLES,
        "census" => 1,
        _ => panic!("unknown phase"),
    };
    for (i, ms) in times.iter_mut().enumerate().take(iterations) {
        let clock = Instant::now();
        app.update();
        *ms = clock.elapsed().as_secs_f64() * 1000.;
        frame += 1;
        assert_eq!(verify(&app, cam, count, mixed), frame);
        if let Some(t) = &trace {
            cpu[i] = t.recording.swap(0, Relaxed);
            let end = t.next.load(Relaxed);
            if i == 0 {
                per_frame = end;
                assert_eq!(per_frame % 2, 0);
                if !mixed {
                    assert_eq!(per_frame as usize, 2 * (copies + 1));
                }
            }
            assert_eq!(end as usize, (i + 1) * per_frame as usize);
        }
    }
    assert_eq!(
        (gpu_benchmark::completed(&app) - start) as usize,
        iterations
    );
    if let Some(t) = trace {
        t.report(&app, copies, per_frame, cpu);
    } else if phase == "census" {
        assert!(!mixed);
        census(&app, cam, size);
    } else {
        times.sort_by(f64::total_cmp);
        eprintln!("wall,{:.5},{:.5}", times[60], times[114]);
    }
    supervision::boundary(&mut app, "after").unwrap();
}
