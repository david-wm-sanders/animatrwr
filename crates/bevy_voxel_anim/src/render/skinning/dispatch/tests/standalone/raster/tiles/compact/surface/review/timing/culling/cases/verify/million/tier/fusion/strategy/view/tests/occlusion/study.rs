//! Paired, synchronous offscreen views. The only depth source is a mesh
//! drawn by Bevy in the same frame. Keep readback and timestamps separate.
use super::*;

fn spawn(app: &mut App, mut tier: Tier, single: bool, first: Option<Entity>) -> Entity {
    let size = tier.size;
    let camera = tier.review.camera(0);
    let image = target(app, size.x, size.y);
    let cam = app
        .world_mut()
        .spawn((
            Camera3d {
                depth_texture_usages: (wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            BevyCamera {
                order: isize::from(first.is_some()),
                clear_color: Color::BLACK.into(),
                ..default()
            },
            image,
            Hdr,
            if single { Msaa::Off } else { Msaa::Sample4 },
            Tonemapping::None,
            camera.view,
            Projection::Perspective(camera.projection),
        ))
        .id();
    app.update();
    let id = render_id(app, cam);
    let prior = first.map(|e| probe(app, e).scratch.clone());
    let world = app.sub_app_mut(RenderApp).world_mut();
    let view = world.get::<ExtractedView>(id).unwrap();
    let key = Key {
        live: false,
        extent: size,
        audit: true,
        single,
        rect: view.viewport,
        format: view.target_format,
    };
    assert_eq!(view.viewport.zw(), size);
    tier.raster = RasterTiles::Eight;
    let pass = Pass::new(world.resource::<Host>(), key, tier, prior.as_ref());
    world.entity_mut(id).insert(Probe(Mutex::new(pass)));
    cam
}

fn probe(app: &App, cam: Entity) -> std::sync::MutexGuard<'_, Pass> {
    app.sub_app(RenderApp)
        .world()
        .get::<Probe>(render_id(app, cam))
        .unwrap()
        .0
        .lock()
        .unwrap()
}

fn gpu(app: &App) -> &RenderResources {
    &app.sub_app(RenderApp)
        .world()
        .resource::<Host>()
        .pipes
        .renderer
        .gpu
}

fn cowboy(x: f32) -> Tier {
    let mut tier = Review::load("near");
    let size = UVec2::new(384, 224);
    let c = Camera::new(size, Vec3::ZERO, Vec3::new(x, 0., 132.));
    tier.review = Review::Offscreen {
        view: c.view,
        projection: c.projection,
        region: URect::from_corners(UVec2::ZERO, size),
    };
    tier.size = size;
    tier
}

// Each panel covers the full height. Its edges are in fractions of the
// viewport half-width at 30 world units from the reference camera.
fn wall(app: &mut App, cam: Entity, left: f32, right: f32) -> Entity {
    let c = probe(app, cam).tier.review.camera(0);
    let width = 30. * (c.projection.fov * 0.5).tan() * c.projection.aspect_ratio;
    let panel = scene::panel(app, Vec3::ZERO, Color::srgb(0.15, 0.33, 0.55), false);
    *app.world_mut().get_mut::<Transform>(panel).unwrap() = c.view
        * Transform::from_xyz(width * (left + right) * 0.5, 0., -30.).with_scale(Vec3::new(
            width * (right - left) / 256.,
            0.2,
            1.,
        ));
    panel
}

fn configure(app: &App, cams: &[Entity], options: Options) {
    for &cam in cams {
        let mut p = probe(app, cam);
        p.options = options;
        p.frame = 0;
    }
}

fn check_flags(gpu: &RenderResources, p: &Pass) {
    assert!(p.frame > 0);
    assert!(
        words::<u32>(gpu, &p.flags)[..p.frame as usize]
            .iter()
            .all(|&s| s == 0)
    );
}

// Count candidate-sample depth failures before winner arbitration. A
// zero-depth hole or equality must never authorise whole-actor rejection.
fn coverage(p: &Pass, gpu: &RenderResources, depth: &[u32], single: bool) -> (usize, usize) {
    let locations = [(96, 32), (224, 96), (32, 160), (160, 224)];
    let lanes = if single {
        &[(128, 128)][..]
    } else {
        &locations[..]
    };
    let mut total = 0;
    let mut failed = 0;
    for [x, y, end, bottom, z, _] in words::<[u32; 6]>(gpu, &p.scratch.records[0]) {
        for j in y / 256..bottom.div_ceil(256) {
            for i in x / 256..end.div_ceil(256) {
                let at = ((j * p.tier.size.x + i) * 4) as usize;
                for (lane, &(dx, dy)) in lanes.iter().enumerate() {
                    if (x..end).contains(&(256 * i + dx)) && (y..bottom).contains(&(256 * j + dy)) {
                        total += 1;
                        failed += usize::from(z < depth[at + lane]);
                    }
                }
            }
        }
    }
    (total, failed)
}

#[derive(PartialEq, Debug)]
struct Output {
    colour: blake3::Hash,
    depth: blake3::Hash,
    opaque: blake3::Hash,
    visible: usize,
}

fn audit(app: &mut App, name: &str, cams: &[Entity], options: Options) -> Vec<Output> {
    configure(
        app,
        cams,
        Options {
            audit: true,
            ..options
        },
    );
    app.update();
    cams.iter()
        .enumerate()
        .map(|(index, &cam)| capture(app, cam, name, index, options))
        .collect()
}

fn capture(app: &mut App, cam: Entity, name: &str, index: usize, options: Options) -> Output {
    let colour = blake3::hash(&screenshot(app, cam));
    let p = probe(app, cam);
    let gpu = gpu(app);
    check_flags(gpu, &p);
    let single = app.world().get::<Msaa>(cam) == Some(&Msaa::Off);
    let wall = words::<u32>(gpu, &p.stream.live.opaque_depth);
    if options.early && std::env::var_os("RWR_PYRAMID").is_some() {
        pyramid::verify(gpu, &p, &wall);
        eprintln!(
            "levels,{name},{index},{:?},{}",
            p.variant.reduction, p.coarse
        );
    }
    let result = words::<u32>(gpu, p.surface.observed.as_ref().unwrap());
    let visible = wall
        .iter()
        .zip(&result)
        .step_by(if single { 4 } else { 1 })
        .filter(|(z, d)| d > z)
        .count();
    let out = Output {
        colour,
        depth: blake3::hash(bytemuck::cast_slice(&result)),
        opaque: blake3::hash(bytemuck::cast_slice(&wall)),
        visible,
    };
    let mask = words::<u32>(gpu, &p.scratch.masks);
    let mut points = [0u32; 2];
    let mut actors = 0;
    for (i, row) in p.tier.case.fixture.jobs.iter().enumerate() {
        for (r, total) in points.iter_mut().enumerate() {
            if mask[r * (mask.len() / 2) + i / 32] & (1u32 << (i % 32)) != 0 {
                *total += row[2];
                actors += usize::from(r == 1);
            }
        }
    }
    let (total, failed) = coverage(&p, gpu, &wall, single);
    if options.early && name.ends_with("wall") {
        assert_eq!((actors, points, total), (0, [0, 0], 0));
    }
    if matches!(options.skin, Skin::Shared) && index == 1 {
        if name.ends_with("split") {
            assert_eq!(points, [1923; 2]);
        } else {
            assert_eq!(points[0], 0);
            assert!(points[1] > 0);
        }
    }
    let mode = match options.skin {
        Skin::Fused => "fused",
        Skin::Shared => "shared",
        Skin::Staged => "staged",
    };
    eprintln!(
        "occlusion_check,{name},{index},{mode},{},{actors},{},{},{total},{failed},{visible},{colour},{},{}",
        options.early, points[0], points[1], out.depth, out.opaque
    );
    out
}

fn compare(app: &mut App, name: &str, cams: &[Entity]) -> Vec<Output> {
    let control = audit(app, name, cams, default());
    let early = Options {
        early: true,
        ..default()
    };
    assert_eq!(control, audit(app, name, cams, early));
    if cams.len() > 1 {
        assert_eq!(
            control,
            audit(
                app,
                name,
                cams,
                Options {
                    skin: Skin::Shared,
                    ..early
                }
            )
        );
    } else if probe(app, cams[0]).tier.per_page() == 1 {
        let fused = Options {
            skin: Skin::Fused,
            ..default()
        };
        let base = audit(app, name, cams, fused);
        assert_eq!(
            base,
            audit(
                app,
                name,
                cams,
                Options {
                    early: true,
                    ..fused
                }
            )
        );
    }
    control
}

fn warm(app: &mut App) {
    for _ in 0..12 {
        app.update();
    }
}

// Asset extraction and PBR specialisation are asynchronous. A fixed
// frame count can still compare a clear view with a compiled wall.
fn wait_for_panel(app: &mut App, cam: Entity, expect: [bool; 2]) {
    for _ in 0..50 {
        app.update();
        {
            let pass = probe(app, cam);
            let depth = words::<u32>(gpu(app), &pass.stream.live.opaque_depth);
            if [depth[0] != 0, depth[depth.len() - 1] != 0] == expect {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("opaque panel failed to reach {expect:?}");
}

fn reveal(app: &mut App, single: bool) {
    let cam = spawn(app, cowboy(0.), single, None);
    let label = |s: &str| format!("{}-{s}", if single { 1 } else { 4 });
    warm(app);
    let clear = compare(app, &label("clear"), &[cam])[0].visible;
    assert!(clear > 0);
    // Locate the actual left contour, then leave only its first six
    // columns exposed. This also catches a too-tight projected box.
    let edge = {
        let pass = probe(app, cam);
        let depth = words::<u32>(gpu(app), pass.surface.observed.as_ref().unwrap());
        let width = u16::try_from(pass.tier.size.x).unwrap();
        let x = depth
            .iter()
            .enumerate()
            .filter(|(_, z)| **z != 0)
            .map(|(index, _)| u16::try_from((index / 4) % usize::from(width)).unwrap())
            .min()
            .unwrap();
        2. * f32::from(x + 6) / f32::from(width) - 1.
    };
    let sliver = wall(app, cam, edge, 1.1);
    wait_for_panel(app, cam, [false, true]);
    let exposed = compare(app, &label("sliver"), &[cam])[0].visible;
    assert!(exposed > 0 && exposed < clear / 4);
    app.world_mut().despawn(sliver);
    let left = wall(app, cam, -1.1, 0.003);
    wait_for_panel(app, cam, [true, false]);
    let corner = compare(app, &label("corner"), &[cam])[0].visible;
    assert!(corner > 0 && corner < clear);
    let right = wall(app, cam, 0.056, 1.1);
    wait_for_panel(app, cam, [true, true]);
    for step in 0..4 {
        probe(app, cam).step = step;
        let slit = compare(app, &label(&format!("door-{step}")), &[cam])[0].visible;
        assert!(slit > 0 && slit < clear);
    }
    app.world_mut().despawn(right);
    app.world_mut().despawn(left);
    probe(app, cam).step = 0;
    let solid = wall(app, cam, -1.1, 1.1);
    wait_for_panel(app, cam, [true, true]);
    assert_eq!(compare(app, &label("wall"), &[cam])[0].visible, 0);
    let second = spawn(app, cowboy(55.), single, Some(cam));
    let pair = [cam, second];
    let views = compare(app, &label("split"), &pair);
    assert!(views[0].visible == 0 && views[1].visible > 0);
    // Move the first camera sideways without advancing the pose.
    for x in [55., 0., 55.] {
        let transform = Transform::from_xyz(x, 0., 132.).looking_at(Vec3::ZERO, Vec3::Y);
        *app.world_mut().get_mut::<Transform>(cam).unwrap() = transform;
        if let Review::Offscreen { view, .. } = &mut probe(app, cam).tier.review {
            *view = transform;
        }
        app.update();
        let pass = probe(app, cam);
        assert_eq!(
            words::<u32>(gpu(app), &pass.scratch.masks)[1],
            u32::from(x > 0.)
        );
    }
    let open = compare(app, &label("reveal"), &pair);
    assert!(open[0].visible > 0);
    app.world_mut().despawn(solid);
    for view in pair {
        app.world_mut().despawn(view);
    }
    app.update();
}

// Time the full app separately from the instrumented GPU interval.
// The supervisor fences each completed update. No per-camera waits.
fn timed(app: &mut App, label: &str, cams: &[Entity], options: Options, profile: bool) {
    const N: u32 = 36;
    configure(app, cams, options);
    warm(app);
    configure(app, cams, options);
    if profile {
        for &cam in cams {
            probe(app, cam).clock = Some(gpu(app).0.wgpu_device().create_query_set(
                &wgpu::QuerySetDescriptor {
                    label: Some("Opaque depth, pyramid, selection, skin, project, raster, compose"),
                    ty: wgpu::QueryType::Timestamp,
                    count: N * STAMPS,
                },
            ));
        }
    }
    let start = gpu_benchmark::completed(app);
    let mut frame = Vec::new();
    for _ in 0..N {
        let t = Instant::now();
        app.update();
        frame.push(t.elapsed().as_secs_f64() * 1e6);
    }
    assert_eq!(gpu_benchmark::completed(app) - start, N);
    let gpu = gpu(app);
    let mut phases = vec![[0.; 7]; N as usize];
    for &cam in cams {
        let mut p = probe(app, cam);
        assert_eq!(p.frame, N);
        check_flags(gpu, &p);
        if let Some(queries) = p.clock.take() {
            let ticks = clock::read_ticks(gpu, &queries);
            let us = f64::from(gpu.1.get_timestamp_period()) / 1000.;
            for (row, values) in phases
                .iter_mut()
                .zip(ticks.as_chunks::<{ STAMPS as usize }>().0)
            {
                for (cost, t) in row.iter_mut().zip(values.windows(2)) {
                    *cost += f64::from(u32::try_from(t[1] - t[0]).unwrap()) * us;
                }
            }
        }
    }
    for (i, v) in frame.iter().enumerate() {
        let [copy, pyramid, mask, skin, project, raster, present] = phases[i];
        eprintln!(
            "occlusion_us,{label},{profile},{i},{v},{copy},{pyramid},{mask},{skin},{project},{raster},{present}"
        );
    }
}

fn measure(app: &mut App, name: &str, cams: &[Entity]) {
    let early = Options {
        early: true,
        ..default()
    };
    if let Some(candidate) = pyramid::Variant::configured("RWR_PYRAMID") {
        let control = pyramid::Variant::configured("RWR_PYRAMID_BASE").unwrap_or_default();
        let trials = [("control", control), ("trial", candidate)];
        // AB then BA with and without timestamps. A/A uses identical modes.
        for (round, order) in [[0, 1], [1, 0], [0, 1], [1, 0]].into_iter().enumerate() {
            for i in order {
                let (tag, variant) = trials[i];
                for &cam in cams {
                    probe(app, cam).variant = variant;
                }
                timed(
                    app,
                    &format!("{name}-{tag}-{round}"),
                    cams,
                    early,
                    round >= 2,
                );
                let p = probe(app, cams[0]);
                eprintln!("levels,{name},{tag},{:?},{}", p.variant.reduction, p.coarse);
            }
        }
        return;
    }
    let trials = if cams.len() > 1 {
        [
            ("duplicate", early),
            (
                "reuse",
                Options {
                    skin: Skin::Shared,
                    ..early
                },
            ),
        ]
    } else {
        [("exact", Options::default()), ("early", early)]
    };
    for (round, order) in [[0, 1], [1, 0], [0, 1]].into_iter().enumerate() {
        for i in order {
            let (method, options) = trials[i];
            timed(
                app,
                &format!("{name}-{method}-{round}"),
                cams,
                options,
                round == 2,
            );
        }
    }
}

fn grid_case(app: &mut App, name: &str, pilot: bool) {
    let tier = if name == "distant" {
        let mut tier = Review::load("full-main");
        let Review::Grid { view, .. } = &mut tier.review else {
            unreachable!()
        };
        *view = grid::camera(2.75);
        tier
    } else {
        Review::load(name)
    };
    let cam = spawn(app, tier, false, None);
    warm(app);
    // At 2.75x distance the entire roster fits behind the original
    // corner. Put the edge through the grid centre for partial cover.
    let corner = if name == "distant" { 0.0 } else { 0.18 };
    for (case, edge) in [
        ("open", None),
        ("corner", Some(corner)),
        ("wall", Some(1.1)),
    ] {
        let panel = edge.map(|x| wall(app, cam, -1.1, x));
        wait_for_panel(app, cam, [edge.is_some(), case == "wall"]);
        let label = format!("{name}-{case}");
        if pilot {
            let visible = compare(app, &label, &[cam])[0].visible;
            assert_eq!(visible == 0, case == "wall");
        } else {
            measure(app, &label, &[cam]);
        }
        if let Some(entity) = panel {
            app.world_mut().despawn(entity);
        }
    }
    if name == "full-main" && (pilot || std::env::var_os("RWR_PYRAMID").is_none()) {
        let capture = spawn(app, Review::load(name), false, Some(cam));
        let cams = [cam, capture];
        if pilot {
            compare(app, "paired-grid", &cams);
        } else {
            measure(app, "paired-grid", &cams);
        }
        app.world_mut().despawn(capture);
    }
    app.world_mut().despawn(cam);
    app.update();
}

pub(super) fn run(app: &mut App) {
    let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
    if pilot {
        for single in [true, false] {
            reveal(app, single);
        }
    }
    for name in ["full-main", "partial-main"] {
        grid_case(app, name, pilot);
    }
    if std::env::var_os("RWR_PYRAMID").is_some() {
        grid_case(app, "distant", pilot);
    }
}
