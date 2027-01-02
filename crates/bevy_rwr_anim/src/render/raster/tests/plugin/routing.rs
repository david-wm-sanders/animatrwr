//! Plan 25, 9.7E. One frozen integrated camera per supervised process.
//! Compare raw and outlined samples before timing. Keep the ID pool fixed.
use super::{activate, demand, recovery, resident, running_cowboy, selected, spawn_actor};
use crate::{
    VoxelCameraFade, VoxelCameraFadeRange,
    components::PendingVoxelCharacter,
    point_pool::tests::read_range_on,
    render::{
        raster::{
            Views,
            pass::CameraPass,
            pipelines::{Pipelines, Slot},
        },
        test_support::camera::render_id,
    },
};
use bevy::{
    prelude::*,
    render::{
        RenderApp,
        renderer::{RenderDevice, RenderQueue},
    },
};
use gpu_benchmark::supervision;
use std::time::Instant;

const SAMPLES: usize = 36;
const PROFILE: u32 = 12;
mod selector;
const POOL: u32 = 4_194_304;

#[derive(Clone, Copy)]
struct Route {
    name: &'static str,
    fine: u32,
    coarse: u32,
    flags: &'static [&'static str],
}

const CONTROL: Route = Route {
    name: "flat64",
    fine: 64,
    coarse: 0,
    flags: &[],
};
const REGION64: Route = Route {
    name: "region64",
    coarse: 64,
    flags: &["REGIONAL"],
    ..CONTROL
};
const ROUTES: [Route; 7] = [
    CONTROL,
    Route {
        name: "flat16",
        fine: 16,
        flags: &["FINE16"],
        ..CONTROL
    },
    Route {
        name: "flat32",
        fine: 32,
        flags: &["FINE32"],
        ..CONTROL
    },
    Route {
        name: "flat128",
        fine: 128,
        flags: &["FINE128"],
        ..CONTROL
    },
    Route {
        name: "region4",
        coarse: 4,
        flags: &["REGIONAL", "COARSE4"],
        ..CONTROL
    },
    Route {
        name: "region16",
        coarse: 16,
        flags: &["REGIONAL", "COARSE16"],
        ..CONTROL
    },
    REGION64,
];

fn scene(app: &mut App, cam: Entity, name: &str) {
    let (model, clip) = running_cowboy();
    if matches!(name, "full" | "partial") {
        demand::roster(app, &clip);
        demand::grid_camera(app, cam, if name == "full" { 1. } else { 0.3 });
        return;
    }
    let (n, distance) = match name {
        "crowd20" => (20, 26.),
        "crowd100" => (100, 26.),
        "ties" => (9, 48.),
        "zoom" => (1, 320. * 0.05_f32.powf(45. / 63.)),
        "near" => (1, 16.),
        "giant" => (1, 26.),
        "fade" => (1, 22.5),
        _ => panic!("unknown routing scene"),
    };
    let joints = &model.rest_particle_positions;
    let centre = joints
        .iter()
        .copied()
        .reduce(Vec3::min)
        .unwrap()
        .midpoint(joints.iter().copied().reduce(Vec3::max).unwrap());
    for i in 0_i16..n {
        let time = if name == "zoom" {
            clip.end_time * 45. / 63.
        } else {
            0.35
        };
        let id = spawn_actor(app, model.clone(), clip.clone(), time);
        app.world_mut().flush();
        let mut actor = app
            .world_mut()
            .get_mut::<PendingVoxelCharacter>(id)
            .unwrap();
        if name == "ties" {
            let offset = if i == 8 {
                Vec3::Z * 25.
            } else {
                Vec3::X * (f32::from(i / 2) - 1.5) * 7.
            };
            actor.transform.translation = offset - centre;
        } else if n == 1 {
            actor.transform.translation = -centre;
        } else if i != 0 {
            actor.transform.translation += Vec3::new(
                (f32::from(i % 10) - 4.5) * 65.,
                (f32::from(i / 10) - 4.5) * 65.,
                -900.,
            );
        }
    }
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::Z * distance;
    if name == "fade" {
        app.world_mut().entity_mut(cam).insert((
            VoxelCameraFade,
            VoxelCameraFadeRange::new(15., 30.).unwrap(),
        ));
    }
    if name == "giant" || std::env::var("RWR_VIEW_WIDTH").unwrap() == "320" {
        app.world_mut()
            .entity_mut(cam)
            .insert(Projection::Perspective(PerspectiveProjection {
                fov: if name == "giant" { 0.19 } else { 0.10 },
                ..default()
            }));
    }
}

fn select(app: &mut App, cam: Entity, r: Route, capacity: u32) {
    recovery::force(app, Some(capacity));
    let world = app.sub_app_mut(RenderApp).world_mut();
    if world.resource::<Views>().test_routing != Some(r.flags) {
        let pipes = Pipelines::queue_with(
            world.resource::<bevy::render::render_resource::PipelineCache>(),
            world.resource::<AssetServer>(),
            true,
            r.flags,
        );
        let id = world
            .resource::<crate::render::raster::Registry>()
            .get::<crate::render::raster::Vanilla>()
            .unwrap()
            .id();
        let mut views = world.resource_mut::<Views>();
        views.test_routing = Some(r.flags);
        views.install_route(id, pipes);
        // The main-world report trails the render world by one update.
        // Consume the previous variant's report before checking readiness.
        app.update();
    }
    activate(app, cam);
}

fn current(app: &App, cam: Entity) -> &CameraPass {
    resident::pass(app.sub_app(RenderApp).world(), render_id(app, cam))
}

fn read(app: &App, pass: &CameraPass, slot: Slot) -> Vec<u8> {
    let world = app.sub_app(RenderApp).world();
    let b = &pass.buffers[&slot];
    read_range_on(
        world.resource::<RenderDevice>(),
        world.resource::<RenderQueue>(),
        b,
        0,
        b.size(),
    )
}

// Reconstruct visits and atomic operations from actual 1/256 px GPU records.
// No counters in timed shaders. One count and one scatter increment per ID.
// Packed shading performs one atomicMax per covered MSAA sample.
fn audit(app: &App, cam: Entity, r: Route, demand: u32) {
    let pass = current(app, cam);
    let l = pass.reservation.layout;
    let extent = l.tiles;
    let fine = extent.element_product();
    let global = fine + l.regional_bins;
    let mut counts = vec![0u32; global as usize + 1];
    let mut visits = 0u64;
    let mut hits = 0u64;
    let mut samples = 0u64;
    let records = read(app, pass, Slot::Records);
    let records: &[[u32; 6]] = bytemuck::cast_slice(&records);
    for &[x, y, a, b, _, _] in records {
        if a <= x || b <= y {
            continue;
        }
        let lo = UVec2::new(x, y);
        let hi = UVec2::new(a, b);
        assert!(hi.cmple(pass.reservation.size * 256).all());
        let first = lo / 2048;
        let last = (hi - 1) / 2048;
        let area = (last - first + 1).element_product();
        hits += u64::from(area);
        for offset in [
            UVec2::new(96, 32),
            UVec2::new(224, 96),
            UVec2::new(32, 160),
            UVec2::new(160, 224),
        ] {
            let span = (hi + 255 - offset) / 256 - (lo + 255 - offset) / 256;
            samples += u64::from(span.x) * u64::from(span.y);
        }
        let stride = extent.x.div_ceil(8);
        if area <= r.fine {
            visits += u64::from(area);
            for row in first.y..=last.y {
                for col in first.x..=last.x {
                    counts[(row * extent.x + col) as usize] += 1;
                }
            }
        } else if (last / 8 - first / 8 + 1).element_product() <= r.coarse {
            for row in first.y / 8..=last.y / 8 {
                for col in first.x / 8..=last.x / 8 {
                    counts[(fine + row * stride + col) as usize] += 1;
                    visits += u64::from((extent.y - row * 8).min(8) * (extent.x - col * 8).min(8));
                }
            }
        } else {
            counts[global as usize] += 1;
            visits += u64::from(fine);
        }
    }
    let headers = read(app, pass, Slot::Headers);
    let headers: &[[u32; 2]] = bytemuck::cast_slice(&headers);
    let cursors = read(app, pass, Slot::Cursors);
    let cursors: &[u32] = bytemuck::cast_slice(&cursors);
    assert_eq!(headers.len(), counts.len());
    assert_eq!(cursors.len(), counts.len());
    let mut offset = 0;
    for (i, (&n, &[start, len])) in counts.iter().zip(headers).enumerate() {
        if i % 256 == 0 {
            offset = 0;
        }
        assert_eq!((start, len, cursors[i]), (offset, n, n), "bin {i}");
        offset += n;
    }
    let local: u32 = counts[..fine as usize].iter().sum();
    let regional: u32 = counts[fine as usize..global as usize].iter().sum();
    let wide = counts[global as usize];
    assert_eq!(local + regional + wide, demand);
    let bytes = headers.len() * 12 + l.blocks as usize * 4;
    eprintln!(
        "audit,{},{},{local},{regional},{wide},{visits},{},{},{samples},{bytes}",
        r.name,
        l.points,
        visits - hits,
        2 * demand
    );
}

fn checked_update(app: &mut App, cam: Entity, expected: u32) -> f64 {
    let (ms, demand) = update(app, cam);
    assert_eq!(demand, expected);
    ms
}

fn update(app: &mut App, cam: Entity) -> (f64, u32) {
    let ms = render_frame(app, cam);
    let pass = current(app, cam);
    (ms, pass.feedback.as_ref().unwrap().completed().unwrap())
}

fn render_frame(app: &mut App, cam: Entity) -> f64 {
    let start = Instant::now();
    app.update();
    let ms = start.elapsed().as_secs_f64() * 1000.;
    assert!(
        selected(app, cam),
        "{:?}",
        app.world()
            .resource::<crate::VoxelRenderStatus>()
            .raster(cam)
    );
    let pass = current(app, cam);
    assert_eq!(
        pass.composed.load(std::sync::atomic::Ordering::Relaxed),
        pass.reservation.layout.actors
    );
    ms
}

// Record the actual integrated dispatches in a separate interval. Resolve
// timestamps only once all measured work has finished.
fn profile(app: &mut App, cam: Entity, expected: u32) -> [f64; 3] {
    let feedback = current(app, cam).feedback.is_some();
    let [_, _, _, bins, shade, contour, _] = profile_stages(app, cam, |app| {
        if feedback {
            checked_update(app, cam, expected);
        } else {
            render_frame(app, cam);
        }
    });
    [bins, shade, contour]
}

/// Six dispatch intervals and the full compute pass, excluding composition.
pub(super) fn profile_stages(app: &mut App, cam: Entity, update: impl FnMut(&mut App)) -> [f64; 7] {
    profile_pass(app, cam, 0, update)
}

fn profile_pass(
    app: &mut App,
    cam: Entity,
    index: usize,
    mut update: impl FnMut(&mut App),
) -> [f64; 7] {
    const COUNT: u32 = PROFILE * 7;
    let device = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .clone();
    let gpu = device.wgpu_device();
    assert!(
        gpu.features()
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES)
    );
    let queries = gpu.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("Integrated raster stages"),
        ty: wgpu::QueryType::Timestamp,
        count: COUNT,
    });
    let id = render_id(app, cam);
    for i in 0..PROFILE {
        let mut views = app
            .sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<Views>();
        views.states.get_mut(&id).unwrap().passes[index].stamps = Some((queries.clone(), 7 * i));
        update(app);
    }
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .states
        .get_mut(&id)
        .unwrap()
        .passes[index]
        .stamps = None;
    let queue = app.sub_app(RenderApp).world().resource::<RenderQueue>();
    let size = u64::from(COUNT) * 8;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("timestamps"),
        size,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.resolve_query_set(&queries, 0..COUNT, &buffer, 0);
    queue.submit([encoder.finish()]);
    let raw = read_range_on(&device, queue, &buffer, 0, size);
    let stamps: &[[u64; 7]] = bytemuck::cast_slice(&raw);
    let views = app.sub_app(RenderApp).world().resource::<Views>();
    let layers = &views.states[&id];
    let shared_depth = index > layers.passes.len() - layers.partial && !views.full_private;
    [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (0, 6)].map(|(start, end)| {
        // Adjacent timestamps bracket no commands when the snapshot was shared.
        if shared_depth && (start, end) == (0, 1) {
            return 0.;
        }
        let mut values = stamps
            .iter()
            .map(|q| {
                let ticks = q[end].checked_sub(q[start]).unwrap();
                assert!(ticks > 0);
                f64::from(u32::try_from(ticks).unwrap()) * f64::from(queue.get_timestamp_period())
                    / 1e6
            })
            .collect::<Vec<_>>();
        values.sort_by(f64::total_cmp);
        values[5].midpoint(values[6])
    })
}

#[test]
#[ignore = "Supervised Ultra compute timestamps for opaque and private surfaces"]
fn profile_fades() {
    use crate::render::test_support::{device, supervised_with};
    use bevy_msaa_oit::{MsaaOit, MsaaOitPlugin};

    let mut app = supervised_with(&device(), |app| {
        app.insert_resource(crate::VoxelRenderPreferences::new(
            crate::VoxelPath::ComputeDirect,
            default(),
        ))
        .insert_resource(crate::VoxelRasterBudget(3 << 30))
        .add_plugins((MsaaOitPlugin, crate::VoxelAnimPlugin));
    });
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let cam = super::Shot::new(&mut app).cam;
    if let Projection::Perspective(p) = &mut *app.world_mut().get_mut::<Projection>(cam).unwrap() {
        p.fov = 60_f32.to_radians();
    }
    app.world_mut().entity_mut(cam).insert((
        Transform::from_xyz(0., 27.5, 100.),
        MsaaOit::default(),
        VoxelCameraFade,
        VoxelCameraFadeRange::new(0., 145.).unwrap(),
    ));
    let (model, clip) = running_cowboy();
    for (x, z) in [(-4., 0.), (4., -30.), (0., -180.)] {
        let id = spawn_actor(&mut app, model.clone(), clip.clone(), 0.2);
        app.world_mut().flush();
        app.world_mut()
            .get_mut::<PendingVoxelCharacter>(id)
            .unwrap()
            .transform
            .translation = Vec3::new(x, 0., z);
    }
    activate(&mut app, cam);
    for _ in 0..20 {
        app.update();
    }
    supervision::admit_timing(&mut app, "private").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for index in 0..3 {
        let ms = profile_pass(&mut app, cam, index, |app| {
            app.update();
            let report = super::lifetime::report(app, cam).unwrap();
            assert!(report.matches_request());
            assert_eq!((report.expected, report.partial), (3, 2));
        });
        eprintln!("private-profile,{index},{ms:?}");
    }
    supervision::boundary(&mut app, "after").unwrap();
}

// Replace scratch without changing the final camera or target.
fn resize_and_restore(
    app: &mut App,
    cam: Entity,
    original: &recovery::Snapshot,
) -> recovery::Snapshot {
    let viewport = app.world().get::<Camera>(cam).unwrap().viewport.clone();
    for v in [
        Some(crate::render::test_support::camera::viewport(0, 0, 160, 90)),
        viewport,
    ] {
        let old = current(app, cam).buffers[&Slot::Raw].id();
        supervision::admit(app, "resize").unwrap();
        app.world_mut().get_mut::<Camera>(cam).unwrap().viewport = v;
        app.update();
        activate(app, cam);
        assert_ne!(current(app, cam).buffers[&Slot::Raw].id(), old);
    }
    let restored = recovery::frame(app, cam, "restored").remove(0);
    assert_eq!(original.samples, restored.samples);
    restored
}

// On a miss fine points write winners directly. Check the actual scatter
// cursors to distinguish retained regional lists from a global collapse.
fn check_scatter(app: &App, cam: Entity) -> &'static str {
    let pass = current(app, cam);
    let layout = pass.reservation.layout;
    let fine = layout.tiles.element_product() as usize;
    let headers = read(app, pass, Slot::Headers);
    let counts: &[[u32; 2]] = bytemuck::cast_slice(&headers);
    let cursors = read(app, pass, Slot::Cursors);
    let written: &[u32] = bytemuck::cast_slice(&cursors);
    assert!(written[..fine].iter().all(|&v| v == 0));
    let large = counts[fine..].iter().map(|h| h[1]).sum::<u32>();
    if large > layout.ids {
        let (&global, local) = written.split_last().unwrap();
        assert!(local.iter().all(|&v| v == 0));
        assert!((1..=layout.points).contains(&global));
        "global"
    } else {
        assert!(written[fine..written.len() - 1].iter().any(|&n| n > 0));
        assert!(
            written[fine..]
                .iter()
                .eq(counts[fine..].iter().map(|h| &h[1]))
        );
        "regional"
    }
}

#[test]
#[ignore = "Supervised adaptive Regional 64 replay against production hashes"]
fn adaptive() {
    let name = std::env::var("RWR_SCENE").unwrap();
    let (mut app, cam) = demand::host();
    supervision::admit(&mut app, "adaptive").unwrap();
    scene(&mut app, cam, &name);
    recovery::force(&mut app, None);
    activate(&mut app, cam);
    let sample = recovery::frame(&mut app, cam, "adaptive").remove(0);
    let pass = current(&app, cam);
    let layout = pass.reservation.layout;
    let feedback = pass.feedback.as_ref().unwrap();
    assert!(feedback.selector.is_none() && layout.regional_bins > 0);
    assert_eq!(feedback.fade, name == "fade");
    assert_eq!(feedback.completed(), Some(sample.demand));
    assert!(layout.ids >= sample.demand);
    audit(&app, cam, REGION64, sample.demand);
    eprintln!(
        "adaptive,{name},{},{},{}",
        sample.samples, sample.demand, layout.ids
    );
    if matches!(name.as_str(), "full" | "fade") {
        resize_and_restore(&mut app, cam, &sample);
    }
    if matches!(name.as_str(), "zoom" | "fade" | "giant" | "ties") {
        recovery::cost(&mut app, cam, "fit");
        for cap in [sample.demand - 1, layout.points] {
            assert!((layout.points..sample.demand).contains(&cap));
            recovery::force(&mut app, Some(cap));
            let miss = recovery::frame(&mut app, cam, "forced").remove(0);
            assert_eq!(current(&app, cam).reservation.layout.ids, cap);
            assert_eq!((miss.samples, miss.demand), (sample.samples, sample.demand));
            let path = check_scatter(&app, cam);
            eprintln!("scatter,{name},{cap},{path}");
            recovery::cost(&mut app, cam, path);
        }
        recovery::force(&mut app, None);
        assert_eq!(
            recovery::frame(&mut app, cam, "resume")[0].samples,
            sample.samples
        );
    }
    super::lifetime::settled(&mut app, 1);
}

#[test]
#[ignore = "Supervised fixed-capacity Ultra check against the isolated flat control"]
fn production() {
    let name = std::env::var("RWR_SCENE").unwrap();
    let flat = std::env::var_os("RWR_FLAT_CONTROL").is_some();
    let resize = std::env::var_os("RWR_RESIZE").is_some();
    let (mut app, cam) = demand::host();
    supervision::admit(&mut app, "production").unwrap();
    scene(&mut app, cam, &name);
    if flat {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<Views>()
            .test_routing = Some(&[]);
    }
    activate(&mut app, cam);
    let mut sample = recovery::frame(&mut app, cam, "start").remove(0);
    if resize {
        sample = resize_and_restore(&mut app, cam, &sample);
    }
    let pass = current(&app, cam);
    let layout = pass.reservation.layout;
    assert!(pass.feedback.is_none());
    assert_eq!(layout.regional_bins == 0, flat);
    assert_eq!(layout.ids, layout.points * 64);
    let ids = |a: &App| {
        [
            Slot::Ids,
            Slot::Headers,
            Slot::Scene,
            Slot::Raw,
            Slot::Output,
        ]
        .map(|s| current(a, cam).buffers[&s].id())
    };
    let before = ids(&app);
    audit(
        &app,
        cam,
        if flat { CONTROL } else { REGION64 },
        sample.demand,
    );
    supervision::admit_timing(&mut app, "isolated").unwrap();
    for _ in 0..60 {
        render_frame(&mut app, cam);
    }
    supervision::boundary(&mut app, "before").unwrap();
    let mut times: [f64; 96] = std::array::from_fn(|_| render_frame(&mut app, cam));
    times.sort_by(f64::total_cmp);
    let [bins, shade, contour] = profile(&mut app, cam, sample.demand);
    supervision::boundary(&mut app, "after").unwrap();
    assert_eq!(ids(&app), before);
    eprintln!(
        "isolated,{name},{flat},{resize},{},{},{},{:.5},{:.5},{bins:.5},{shade:.5},{contour:.5}",
        sample.samples,
        layout.ids,
        sample.demand,
        times[47].midpoint(times[48]),
        times[91]
    );
}

// Inject exact half-open boxes into the projected record buffer for a
// single update. The real projection and source colours return on the next.
fn edges(app: &mut App, cam: Entity, all_tiers: bool) -> recovery::Snapshot {
    let id = render_id(app, cam);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let queue = world.resource::<RenderQueue>().clone();
    let mut views = world.resource_mut::<Views>();
    let pass = &mut views.states.get_mut(&id).unwrap().passes[0];
    let mut records = vec![[0u32; 6]; pass.reservation.layout.points as usize];
    let [w, h] = (pass.reservation.size * 256).to_array();
    let z = 0.5f32.to_bits();
    let unit = 64 * 256;
    // Exactly 8x8 tiles. Extend by 1/256 px and it needs 9x9.
    records[0] = [0, 0, unit, unit, z, 0];
    records[1] = [unit, 0, 2 * unit + 1, unit + 1, z, 0];
    records[2] = [w - unit - 128, h - unit - 128, w, h, z, 0];
    if all_tiers {
        records[3] = [0, 0, w, h, z, 0];
        // Regional demand alone exceeds a one-ID-per-point allocation.
        // Include a subpixel boundary at the first MSAA location and
        // ties that must resolve to the same rank in every route.
        records[4..604].fill([96, 32, unit + 96, unit + 32, z, 0]);
    }
    queue.write_buffer(
        &pass.buffers[&Slot::Records],
        0,
        bytemuck::cast_slice(&records),
    );
    pass.frozen_records = true;
    let snapshot = recovery::frame(app, cam, "edge").remove(0);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .states
        .get_mut(&id)
        .unwrap()
        .passes[0]
        .frozen_records = false;
    snapshot
}

#[test]
#[ignore = "Supervised exact boundaries, partial regions, ties and forced overflow"]
fn boundaries() {
    let (mut app, cam) = demand::host();
    scene(&mut app, cam, "zoom");
    for all_tiers in [false, true] {
        let mut reference = None;
        for r in ROUTES {
            select(&mut app, cam, r, POOL);
            let s = edges(&mut app, cam, all_tiers);
            audit(&app, cam, r, s.demand);
            assert_eq!(*reference.get_or_insert(s.samples), s.samples);
            if all_tiers && r.coarse != 0 {
                let n = current(&app, cam).reservation.layout.points;
                assert!(s.demand > n + 1);
                for cap in [s.demand - 1, n] {
                    select(&mut app, cam, r, cap);
                    let miss = edges(&mut app, cam, true);
                    assert_eq!((miss.demand, miss.samples), (s.demand, s.samples));
                }
            }
        }
    }
    super::lifetime::settled(&mut app, 1);
}

#[test]
#[ignore = "Supervised Ultra 9.7E flat and regional routing"]
fn compare_routes() {
    let name = std::env::var("RWR_SCENE").unwrap();
    let (mut app, cam) = demand::host();
    supervision::admit(&mut app, "routing").unwrap();
    scene(&mut app, cam, &name);
    let mut reference = None;
    let mut trials = vec![];
    for r in ROUTES {
        select(&mut app, cam, r, POOL);
        let s = &recovery::frame(&mut app, cam, r.name)[0];
        assert!(s.demand <= POOL);
        assert_eq!(*reference.get_or_insert(s.samples), s.samples);
        assert_eq!(
            app.world()
                .resource::<crate::VoxelRenderStatus>()
                .raster(cam)
                .unwrap()
                .partial,
            usize::from(name == "fade")
        );
        audit(&app, cam, r, s.demand);
        trials.push((r, POOL, s.demand));
        if (r.coarse > 0 || r.name == "flat64")
            && matches!(name.as_str(), "ties" | "zoom" | "near" | "fade")
        {
            let min = current(&app, cam).reservation.layout.points;
            for cap in [s.demand - 1, min] {
                if cap < min || cap >= s.demand {
                    continue;
                }
                select(&mut app, cam, r, cap);
                let miss = &recovery::frame(&mut app, cam, "forced")[0];
                assert_eq!((miss.samples, miss.demand), (s.samples, s.demand));
                if cap == s.demand - 1 && matches!(name.as_str(), "ties" | "zoom") {
                    trials.push((r, cap, s.demand));
                }
            }
        }
    }
    eprintln!("parity,{name},{}", reference.unwrap());
    supervision::admit_timing(&mut app, "routing").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for round in 0..2 {
        for &(r, cap, expected) in &trials {
            select(&mut app, cam, r, cap);
            for _ in 0..8 {
                checked_update(&mut app, cam, expected);
            }
            let mut wall = [0.; SAMPLES];
            for v in &mut wall {
                *v = checked_update(&mut app, cam, expected);
            }
            wall.sort_by(f64::total_cmp);
            let [bin, shade, _] = profile(&mut app, cam, expected);
            eprintln!(
                "route,{name},{},{},{round},{:.5},{:.5},{bin:.5},{shade:.5}",
                r.name,
                expected > cap,
                wall[17].midpoint(wall[18]),
                wall[34]
            );
        }
        trials.reverse();
    }
    supervision::boundary(&mut app, "after").unwrap();
}

// The first route of a sweep can include cold host overhead. Keep this
// separate from profiling and estimate noise with same-route pairs first.
#[test]
#[ignore = "Supervised warm A/A and A/B confirmation of regional bins"]
fn confirm_routes() {
    let name = std::env::var("RWR_SCENE").unwrap();
    let (mut app, cam) = demand::host();
    supervision::admit(&mut app, "pairs").unwrap();
    scene(&mut app, cam, &name);
    let routes = [CONTROL, REGION64];
    let mut reference = None;
    let demand = routes.map(|r| {
        select(&mut app, cam, r, POOL);
        let s = &recovery::frame(&mut app, cam, r.name)[0];
        assert_eq!(*reference.get_or_insert(s.samples), s.samples);
        assert!(s.demand <= POOL);
        s.demand
    });
    eprintln!("parity,{name},{}", reference.unwrap());
    let force = name == "zoom";
    if force {
        for (r, n) in routes.into_iter().zip(demand) {
            assert!(n > current(&app, cam).reservation.layout.points);
            select(&mut app, cam, r, n - 1);
            let s = &recovery::frame(&mut app, cam, "forced")[0];
            assert_eq!(Some(s.samples), reference);
        }
    }
    supervision::admit_timing(&mut app, "pairs").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for miss in [false, true].into_iter().take(1 + usize::from(force)) {
        let capacity = |n: u32| if miss { n - 1 } else { POOL };
        select(&mut app, cam, CONTROL, capacity(demand[0]));
        for _ in 0..96 {
            checked_update(&mut app, cam, demand[0]);
        }
        for (round, sides) in [[0, 0], [0, 0], [0, 0], [0, 1], [1, 0], [1, 0], [0, 1]]
            .into_iter()
            .enumerate()
        {
            for i in sides {
                let route = routes[i];
                let n = demand[i];
                select(&mut app, cam, route, capacity(n));
                for _ in 0..24 {
                    checked_update(&mut app, cam, n);
                }
                let mut wall = [0.; SAMPLES];
                for v in &mut wall {
                    *v = checked_update(&mut app, cam, n);
                }
                wall.sort_by(f64::total_cmp);
                eprintln!(
                    "paired,{name},{miss},{round},{},{:.5},{:.5}",
                    route.name,
                    wall[17].midpoint(wall[18]),
                    wall[34]
                );
            }
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
}
