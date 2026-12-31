//! Plan 25, 9.7D/G.3. Reuse the 8F synthetic geometry and motion under
//! production ECS playback, visibility, camera admission and composition.
use super::{activate, demand, recovery, running_cowboy, selected};
use crate::{
    VoxelAnimSet,
    components::{AnimationPlayer, SkeletonData},
    render::{
        raster::{
            Issue, Views, audit, capacity, check_device,
            layout::{Layout, Reservation, charge},
            pipelines,
        },
        test_support::{
            camera::render_id,
            scale::{
                Geometry, Shape, Workload,
                fixture::{PHASE_COUNT, adapt_synthetic, patch, spacing},
            },
        },
    },
    spawn_voxel_character_with_playback,
};
use bevy::{
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        render_resource::{BufferId, WgpuLimits},
        renderer::RenderDevice,
    },
};
use bevy_rwr_assets::VoxelAnimationAsset;
use gpu_benchmark::supervision;
use std::time::Instant;

// Retain the historical qualification limit alongside the new host budget.
const BUDGET: u64 = 2 << 30;
const ULTRA_BUDGET: u64 = 3 << 30;
const HD: UVec2 = UVec2::new(1920, 1080);
const SPLIT_LIMIT: u32 = 2048;

fn reservation(
    size: UVec2,
    counts: &[u32],
    pages: [(BufferId, u64); 2],
    limits: &WgpuLimits,
    routing: &[&str],
) -> Reservation {
    assert!(
        limits.max_storage_buffers_per_shader_stage
            >= pipelines::required_storage_buffers(true, routing)
    );
    let mut l = Layout::for_route(size, counts, limits, routing).unwrap();
    l.ids = capacity::initial(l.points).unwrap();
    Reservation::with_layout(UVec4::new(0, 0, size.x, size.y), size, l, pages, limits)
        .unwrap()
        .with_feedback()
}

fn check_scale(
    w: &Workload,
    size: UVec2,
    limits: &WgpuLimits,
    routing: &[&str],
) -> (Reservation, Layout) {
    assert!(w.actors.next_power_of_two() <= crate::poses::MAX_POSE_SLOTS);
    let points = u64::from(w.per_actor);
    assert!(u32::try_from(points * 6).is_ok());
    assert!(points.next_power_of_two().max(16384) * 6 * 4 <= limits.max_buffer_size);
    let pose_bytes =
        u64::from(w.actors.next_power_of_two()) * size_of::<crate::poses::Pose>() as u64;
    let pages = [(BufferId::new(), points * 8), (BufferId::new(), pose_bytes)];
    let counts = vec![w.per_actor; w.actors as usize];
    let view = reservation(size, &counts, pages, limits, routing);
    let live = charge([view].into_iter(), BUDGET).unwrap();
    assert_eq!(view.layout.points, w.points);
    // Verify with a smaller group limit. The outgoing and incoming
    // layouts overlap, retaining the same ID pool and its mailbox.
    let split_limits = WgpuLimits {
        max_compute_workgroups_per_dimension: SPLIT_LIMIT
            .min(limits.max_compute_workgroups_per_dimension),
        ..limits.clone()
    };
    let split = reservation(size, &counts, pages, &split_limits, routing);
    assert!(split.layout.projection_groups.y > 1);
    let extra = split.admit(Some(view), true, &[view], BUDGET).unwrap();
    let peak = charge([view, extra].into_iter(), BUDGET).unwrap();
    eprintln!(
        "preflight,{},{},{live},{peak},{:?}",
        w.points, w.actors, view.layout
    );
    (view, split.layout)
}

#[test]
fn preflight() {
    let limits = WgpuLimits {
        max_storage_buffers_per_shader_stage: 9,
        max_storage_buffer_binding_size: 2 << 30,
        max_buffer_size: 4 << 30,
        ..default()
    };
    for shape in [Shape::Dense, Shape::Many] {
        for m in [1, 5, 10] {
            let w = Workload::new(m * 1_000_000, shape, Geometry::Shared).unwrap();
            let (flat, _) = check_scale(&w, HD, &limits, &[]);
            let (regional, _) = check_scale(&w, HD, &limits, pipelines::REGIONAL_64);
            assert_eq!(flat.layout.regional_bins, 0);
            assert_eq!(regional.layout.regional_bins, 30 * 17);
            assert_eq!(regional.layout.ids, flat.layout.ids);
        }
    }
    let pages = [(BufferId::new(), 5_227_200 - 1088), (BufferId::new(), 1088)];
    // Round every actor up for a conservative job and projection count.
    let mut counts = [1_u32; 274];
    counts[0] = 577_013 - 273;
    for size in [HD, UVec2::new(2560, 1440), HD * 2] {
        let grid = reservation(size, &counts, pages, &limits, pipelines::REGIONAL_64);
        let private = reservation(size, &[1923], pages, &limits, pipelines::REGIONAL_64);
        let mut grown = grid.layout;
        grown.ids += grown.ids / 2;
        let replacement = Reservation::with_layout(
            UVec4::new(0, 0, size.x, size.y),
            size,
            grown,
            pages,
            &limits,
        )
        .unwrap()
        .with_feedback()
        .admit(Some(grid), true, &[grid], BUDGET)
        .unwrap();
        // A grid change can hold the outgoing and replacement opaque passes
        // through admission. A private draw borrows its view's screen planes.
        let follower = private.follower();
        let held = [grid, grid];
        let peak = charge(held.into_iter().chain([follower]), ULTRA_BUDGET).unwrap();
        assert_eq!(follower.admit(None, true, &held, peak), Ok(follower));
        assert_eq!(
            follower.admit(None, true, &held, peak - 1),
            Err(Issue::Budget)
        );
        let mut totals = Vec::new();
        for views in [
            vec![grid],
            vec![grid, replacement],
            vec![grid, follower],
            vec![grid, grid],
            vec![grid, grid, private], // Previous independent-plane estimate.
        ] {
            let bytes = charge(views.iter().copied(), u64::MAX).unwrap();
            assert_eq!(charge(views.into_iter(), BUDGET).is_ok(), bytes <= BUDGET);
            totals.push(bytes);
        }
        assert!(totals[2] <= BUDGET);
        assert_eq!(totals[3] > BUDGET, size.x == 3840);
        assert!(totals[..4].iter().all(|&bytes| bytes <= ULTRA_BUDGET));
        assert_eq!(totals[4] > ULTRA_BUDGET, size.x == 3840);
        eprintln!("admission,{size:?},{totals:?}");
    }
}

// F12 shares the live character's points, but owns a frozen pose page.
// A standalone photograph has no concurrent live camera. Exercise the
// production admission calculation at both the old and new host limits.
#[test]
fn capture_and_resize_admission() {
    let pages = [(BufferId::new(), 1923 * 8), (BufferId::new(), 1088)];
    let frozen = [pages[0], (BufferId::new(), 1088)];
    for adaptive in [false, true] {
        let limits = WgpuLimits {
            max_storage_buffers_per_shader_stage: 9,
            max_storage_buffer_binding_size: 256 << 20,
            ..default()
        };
        let mut old = None;
        for size in [HD, UVec2::new(2560, 1440), HD * 2] {
            let rect = UVec4::new(0, 0, size.x, size.y);
            let mut layout = Layout::new(size, &[1923], &limits).unwrap();
            if adaptive {
                layout.ids = capacity::initial(layout.points).unwrap();
            }
            let reserve = |inputs, previous, held: &[Reservation], budget| {
                capacity::admit(layout, previous, adaptive, held, budget, |l| {
                    Reservation::with_layout(rect, size, l, inputs, &limits)
                })
            };
            let (live, _) = reserve(pages, None, &[], BUDGET).unwrap();
            let (shot, _) = reserve(frozen, None, &[], BUDGET).unwrap();
            let single = charge([shot].into_iter(), BUDGET).unwrap();
            let pair = charge([live, shot].into_iter(), u64::MAX).unwrap();
            assert_eq!(pair, 2 * single - pages[0].1);
            assert!(reserve(frozen, None, &[live], pair).is_ok());
            assert_eq!(reserve(frozen, None, &[live], pair - 1), Err(Issue::Budget));
            assert_eq!(
                reserve(frozen, None, &[live], BUDGET).is_ok(),
                size != HD * 2
            );
            assert!(reserve(frozen, None, &[live], ULTRA_BUDGET).is_ok());
            let (_, extra) = reserve(pages, old, old.as_slice(), BUDGET).unwrap();
            let resize = charge(old.into_iter().chain([extra]), BUDGET).unwrap();
            if let Some(outgoing) = old {
                let held = [outgoing, extra];
                let combined = charge(held.into_iter().chain([shot]), u64::MAX).unwrap();
                assert!(reserve(frozen, None, &held, ULTRA_BUDGET).is_ok());
                assert_eq!(
                    reserve(frozen, None, &held, BUDGET).is_ok(),
                    combined <= BUDGET
                );
                assert_eq!(
                    reserve(pages, old, &[outgoing], resize - 1),
                    Err(Issue::Budget)
                );
            }
            eprintln!(
                "capture-admission,{adaptive},{},{single},{pair},{resize}",
                size.x
            );
            old = Some(live);
        }
    }
}

#[test]
fn binding_limit_depends_on_route_and_resolution() {
    let pages = [(BufferId::new(), 577_013 * 8), (BufferId::new(), 1088)];
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 128 << 20,
        ..default()
    };
    for size in [HD, UVec2::new(2560, 1440), HD * 2] {
        let rect = UVec4::new(0, 0, size.x, size.y);
        let mut layout = Layout::new(size, &[577_013], &limits).unwrap();
        let check = |l| Reservation::with_layout(rect, size, l, pages, &limits);
        assert_eq!(check(layout), Err(Issue::Binding));
        layout.ids = capacity::initial(layout.points).unwrap();
        assert_eq!(check(layout).is_ok(), size != HD * 2);
    }
}

pub(super) fn spawn(app: &mut App, cam: Entity, shape: Shape, w: &Workload, expansion: f32) {
    let (mut model, clip) = running_cowboy();
    let extent = shape.extent();
    model.points.clear();
    patch(&mut model.points, extent, 0);
    assert_eq!(model.points.len(), w.per_actor as usize);
    let end = clip.end_time;
    let asset = app.world_mut().resource_mut::<Assets<_>>().add(model);
    let animations = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(VoxelAnimationAsset {
            clips: vec![clip],
            name_to_index: [("running".into(), 0)].into(),
        });
    let origin = UVec2::new(w.columns - 1, w.rows - 1).as_vec2() * 0.5;
    let mut commands = app.world_mut().commands();
    for i in 0..w.actors {
        let cell = w.actor(i).unwrap().cell;
        let pos = (cell.as_vec2() - origin) * spacing(extent).as_vec2();
        let phase =
            f32::from(u16::try_from(i).unwrap()) / f32::from(u16::try_from(w.actors).unwrap());
        spawn_voxel_character_with_playback(
            &mut commands,
            asset.clone(),
            animations.clone(),
            Transform::from_translation(pos.extend(0.)),
            AnimationPlayer {
                clip_name: "running".into(),
                time: phase * end,
                playing: false,
                speed: 1.,
            },
        );
    }
    app.world_mut().flush();
    app.world_mut().entity_mut(cam).insert((
        Transform::from_xyz(0., 0., 5500.),
        Projection::Perspective(PerspectiveProjection {
            fov: 2. * ((4.5_f32.to_radians() * 0.5).tan() * expansion).atan(),
            far: 12000.,
            ..default()
        }),
    ));
    // Keep independent clocks at identical phases on both APIs.
    app.add_systems(
        Update,
        (move |mut actors: Query<&mut AnimationPlayer>, mut step: Local<u16>| {
            let _timer = crate::animation::profile::CLOCK_OVERRIDE.start();
            let phase = f32::from(*step % 4) * 0.25;
            let count = f32::from(u16::try_from(actors.iter().len()).unwrap());
            for (i, mut actor) in actors.iter_mut().enumerate() {
                actor.time = (phase + f32::from(u16::try_from(i).unwrap()) / count).fract() * end;
            }
            *step = (*step + 1) % 4;
        })
        .after(VoxelAnimSet::Spawn)
        .before(VoxelAnimSet::Animate),
    );
    app.add_systems(
        Update,
        (|mut poses: Query<&mut SkeletonData>| {
            let _timer = crate::animation::profile::ADAPT.start();
            for mut pose in &mut poses {
                pose.skin_matrices = adapt_synthetic(&pose.skin_matrices);
            }
        })
        .after(VoxelAnimSet::Animate)
        .before(VoxelAnimSet::UploadMaterials),
    );
}

fn check_frame(app: &App, cam: Entity, expected: Layout) -> u32 {
    assert!(selected(app, cam));
    let views = app.sub_app(RenderApp).world().resource::<Views>();
    let layers = views.active(render_id(app, cam)).unwrap();
    let [pass] = &layers.passes[..] else {
        panic!("expected one pass")
    };
    let l = pass.reservation.layout;
    assert_eq!(l, expected);
    assert_eq!(
        pass.composed.load(std::sync::atomic::Ordering::Relaxed),
        l.actors
    );
    let feedback = pass.feedback.as_ref().unwrap();
    assert!(feedback.selector.is_none());
    let demand = feedback.completed().unwrap();
    assert!(demand > 0 && demand <= l.ids);
    demand
}

// Add the marker only after the wall-time series. This synchronous host
// includes main-world updates, extraction and preparation up to Render.
fn profile(app: &mut App, cam: Entity, layout: Layout) {
    #[derive(Resource)]
    struct Prepared(Instant);
    app.sub_app_mut(RenderApp)
        .insert_resource(Prepared(Instant::now()))
        .add_systems(
            Render,
            (|mut t: ResMut<Prepared>| t.0 = Instant::now())
                .after(RenderSystems::Prepare)
                .before(RenderSystems::Render),
        );
    let mut cpu = Vec::new();
    let [snapshot, skin, project, bins, shade, contours, total] =
        super::routing::profile_stages(app, cam, |app| {
            let start = Instant::now();
            app.update();
            let end = app.sub_app(RenderApp).world().resource::<Prepared>().0;
            cpu.push(end.checked_duration_since(start).unwrap().as_secs_f64() * 1000.);
            check_frame(app, cam, layout);
        });
    cpu.sort_by(f64::total_cmp);
    let mid = cpu.len() / 2;
    let prep = cpu[mid - 1].midpoint(cpu[mid]);
    eprintln!(
        "scale-profile,{prep:.5},{snapshot:.5},{skin:.5},{project:.5},{bins:.5},{shade:.5},{contours:.5},{total:.5}"
    );
}

fn qualify(shape: Shape) {
    let m = std::env::var("RWR_SCALE").unwrap().parse::<u32>().unwrap();
    let expansion = match m {
        1 => 1.,
        5 => 2.,
        10 => 2.8,
        _ => panic!("unsupported tier"),
    };
    let w = Workload::new(m * 1_000_000, shape, Geometry::Shared).unwrap();
    let (mut app, cam) = demand::host();
    let device = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .clone();
    let view = app.world().get::<Camera>(cam).unwrap();
    let size = view.viewport.as_ref().unwrap().physical_size;
    let flat = std::env::var_os("RWR_FLAT_CONTROL").is_some();
    let routing = if flat { &[] } else { pipelines::REGIONAL_64 };
    assert_eq!(app.world().get::<Msaa>(cam), Some(&Msaa::Sample4));
    let limits = device.limits();
    check_device(
        device.features(),
        &limits,
        pipelines::required_storage_buffers(true, routing),
    )
    .unwrap();
    let (planned, split_layout) = check_scale(&w, size, &limits, routing);
    assert_eq!(planned.layout.actors, w.actors);
    supervision::admit(&mut app, "scale").unwrap();
    recovery::force(&mut app, None);
    if flat {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<Views>()
            .test_routing = Some(routing);
    }
    spawn(&mut app, cam, shape, &w, expansion);
    activate(&mut app, cam);
    let mut hashes = Vec::new();
    for (limit, layout) in [(None, planned.layout), (Some(SPLIT_LIMIT), split_layout)] {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<Views>()
            .test_group_limit = limit;
        for _ in 0..PHASE_COUNT {
            let frame = recovery::frame(&mut app, cam, "scale");
            check_frame(&app, cam, layout);
            hashes.push(frame[0].samples);
        }
    }
    assert_eq!(hashes[..PHASE_COUNT], hashes[PHASE_COUNT..]);
    assert!(hashes[..PHASE_COUNT].windows(2).all(|p| p[0] != p[1]));
    eprintln!("phases,{:?}", &hashes[..PHASE_COUNT]);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .test_group_limit = None;
    for _ in 0..12 {
        app.update();
        check_frame(&app, cam, planned.layout);
    }
    let inventory = audit::inspect(&app, "scale");
    assert_eq!(
        inventory.estimate,
        charge([planned].into_iter(), BUDGET).unwrap()
    );
    supervision::admit_timing(&mut app, "scale").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let mut samples = [0.; 36];
    let mut peak = 0;
    let mut ids = 0;
    for time in &mut samples {
        let now = Instant::now();
        app.update();
        *time = now.elapsed().as_secs_f64() * 1000.;
        ids = ids.max(check_frame(&app, cam, planned.layout));
        peak = peak.max(
            device
                .wgpu_device()
                .generate_allocator_report()
                .unwrap()
                .total_allocated_bytes,
        );
    }
    profile(&mut app, cam, planned.layout);
    supervision::boundary(&mut app, "after").unwrap();
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "scale-result,{shape:?},{m},{},{ids},{peak},{:.5},{:.5},{}",
        w.actors,
        samples[17].midpoint(samples[18]),
        samples[34],
        samples.iter().filter(|&&ms| ms > 16.67).count()
    );
}

#[test]
#[ignore = "Supervised integrated 8F dense actors"]
fn scale_dense() {
    qualify(Shape::Dense);
}

#[test]
#[ignore = "Supervised integrated 8F many actors"]
fn scale_many() {
    qualify(Shape::Many);
}
