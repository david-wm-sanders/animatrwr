//! Drive the real LAB BENCH camera once per update. The opaque and rear-only
//! replays isolate changes of visible geometry from changes of opacity.
use super::*;
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::{VoxelCameraFade, VoxelCameraFadeRange, VoxelViewReport};
use std::sync::mpsc;

struct Sample {
    eye: Vec3,
    time: f32,
}

fn points<'a>(
    model: &'a VoxelModelAsset,
    pose: &'a SkeletonData,
) -> impl Iterator<Item = Vec3> + 'a {
    model.points.iter().map(|point| {
        pose.skin_matrices[point.bone_index as usize].transform_point3(point.position.as_vec3())
    })
}

fn route(centre: Vec3, tips: [Vec3; 3], near: f32) -> Vec<Sample> {
    // The grid walks at 80 units/s. Keep animation time deterministic even
    // when the foreground is hidden or a readback takes longer than a tick.
    let step = 80. / 60.;
    let mut path = Vec::new();
    let mut add = |eye, tick: i16| {
        path.push(Sample {
            eye,
            time: 0.2 + f32::from(tick) / 60.,
        });
    };
    for moving in [false, true] {
        for i in 0_i16..=36 {
            let distance = 9. + f32::from((i - 18).abs()) * step;
            add(centre + Vec3::Z * distance, if moving { i } else { 0 });
        }
        if !moving {
            for i in -24_i16..=24 {
                add(centre + Vec3::new(f32::from(i) * step, 0., 14.), 0);
            }
        }
    }
    // Aim at protrusions so the clipped voxel actually covers the optical axis.
    for (index, tip) in tips.into_iter().enumerate() {
        for i in (0_i16..=32).rev() {
            add(tip + Vec3::Z * (near + (f32::from(i) - 8.5) * 0.125), 0);
        }
        if index == 0 {
            for tick in 0..=30 {
                add(centre + Vec3::Z * 22.5, tick);
            }
        }
    }
    path
}

fn trace(
    index: usize,
    eye: Vec3,
    distance: f32,
    near: f32,
    model: &VoxelModelAsset,
    pose: &SkeletonData,
) {
    let mut closest = f32::INFINITY;
    let mut clipped = 0;
    let mut winner = None;
    let mut z = f32::INFINITY;
    for (id, p) in points(model, pose).enumerate() {
        let delta = eye - p;
        closest = closest.min(delta.z);
        clipped += usize::from(delta.z < near);
        // CPU prediction for the default 1.5-unit square, not a GPU ID readback.
        if delta.z >= near && delta.z < z && delta.truncate().abs().max_element() < 0.75 {
            z = delta.z;
            winner = Some(id);
        }
    }
    eprintln!("probe {index} {distance} {near} {closest} {clipped} {winner:?} {z} {eye:?}");
}

fn prepare_pair(
    app: &mut App,
    cam: Entity,
    front: Entity,
    back: Entity,
) -> Handle<VoxelModelAsset> {
    let world = app.world_mut();
    // Preserve the original enlarged backdrop unless comparing with the
    // unit-scale panda in the camera_fade_levels fixture.
    if env::var_os("RWR_FADE_UNIT_REAR").is_some() {
        world
            .entity_mut(back)
            .insert(Transform::from_xyz(0., 0., -65.));
    }
    world.entity_mut(back).insert(Visibility::Inherited);
    world.entity_mut(front).insert(Visibility::Inherited);
    for mut player in world.query::<&mut AnimationPlayer>().iter_mut(world) {
        player.playing = false;
        player.clip_name = "running".into();
        player.time = 0.2;
    }
    settle(app, cam, 2..=2);
    app.world().get::<VoxelModelRef>(front).unwrap().0.clone()
}

// Run the proximity pass last so both controls use the ordinary camera.
fn start_pass(app: &mut App, cam: Entity, front: Entity, mode: &str, eye: Vec3) -> Observation {
    let world = app.world_mut();
    world.entity_mut(front).insert(if mode == "rear" {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
    if mode == "fade" {
        // The snowman is already partial at the first sample (33 units).
        // Approach from outside the fade band to warm the surface pipelines.
        // Draw counts alone cannot signal private pipeline readiness on Medium.
        world.entity_mut(cam).insert((
            VoxelCameraFade,
            Transform::from_translation(eye + Vec3::Z * 12.),
        ));
        for _ in 0..20 {
            app.update();
        }
    }
    let world = app.world_mut();
    world
        .entity_mut(cam)
        .insert(Transform::from_translation(eye));
    world.get_mut::<AnimationPlayer>(front).unwrap().time = 0.2;
    let n = if mode == "rear" { 1 } else { 2 };
    settle(app, cam, n..=n)
}

// Tag readbacks at submission. Completion can lag by several updates.
fn capture(world: &mut World, index: usize, sender: mpsc::Sender<(usize, Vec<u8>)>) {
    let shot = camera_shot(world);
    world
        .spawn(shot)
        .observe(move |event: On<ScreenshotCaptured>| {
            sender
                .send((index, event.image.data.clone().unwrap()))
                .unwrap();
        });
}

#[test]
#[ignore = "supervised High or Ultra mixed-model fade with the installed vanilla pair"]
fn mixed_model_fade() {
    assert!(matches!(profile().as_str(), "high" | "ultra"));
    sweep_pair(false);
}

#[test]
#[ignore = "supervised High or Ultra OIT trial with the installed vanilla pair"]
fn oit_pair_fade() {
    assert!(matches!(profile().as_str(), "high" | "ultra"));
    sweep_pair(true);
}

fn sweep_pair(trial: bool) {
    let (mut app, cam, snow, panda) =
        arrange_pair("soldier_snowman", start_configured(true, true, SIZE, trial));
    assert_eq!(
        app.world().get::<bevy_msaa_oit::MsaaOit>(cam).is_some(),
        trial
    );
    for (actor, x) in [(snow, -32.5), (panda, 32.5)] {
        app.world_mut()
            .entity_mut(actor)
            .insert((Visibility::Inherited, Transform::from_xyz(x, 0., 0.)));
    }
    // Keep both actors in the frustum while crossing the middle of a grid cell.
    if let Projection::Perspective(p) = &mut *app.world_mut().get_mut::<Projection>(cam).unwrap() {
        p.fov = 115_f32.to_radians();
    }
    // Warm both paths on a known partial actor. An opaque High frame alone
    // can be ready before the private surface pipelines have compiled.
    app.world_mut()
        .entity_mut(cam)
        .insert((VoxelCameraFade, Transform::from_xyz(-5.5, 28., 10.5)));
    let start = Instant::now();
    loop {
        settle(&mut app, cam, 2..=2);
        let status = app.world().resource::<VoxelRenderStatus>();
        if status.raster(cam).is_some_and(|r| r.partial == 1)
            || status
                .view(cam)
                .is_some_and(VoxelViewReport::has_indirect_fade)
        {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "private fade pending"
        );
    }
    // At +6 the snowman is 39.78 units away and the panda 28.32.
    // Only automatic reach makes both partial. Enter and leave that
    // position on the same view with each policy, including fade off.
    for (mode, centre, crossing) in [("automatic", 1, 2), ("fixed", 0, 1), ("disabled", 0, 0)] {
        if mode == "fixed" {
            app.world_mut()
                .entity_mut(cam)
                .insert(VoxelCameraFadeRange::default());
        } else if mode == "disabled" {
            app.world_mut()
                .entity_mut(cam)
                .remove::<(VoxelCameraFade, VoxelCameraFadeRange)>();
        }
        let near = usize::from(mode != "disabled");
        for (dx, partial) in [
            (0., centre),
            (6., crossing),
            (0., centre),
            (-3., centre),
            (3., centre),
            (-6., near),
            (8., near),
            (0., centre),
        ] {
            app.world_mut()
                .entity_mut(cam)
                .insert(Transform::from_xyz(0.5 + dx, 28., 10.5));
            check_pair_route(&mut app, cam, mode, dx, partial, trial);
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

fn check_pair_route(app: &mut App, cam: Entity, mode: &str, dx: f32, partial: usize, trial: bool) {
    let fallback = partial == 2 && !trial;
    if fallback {
        // The ordinary fallback cannot satisfy settle's native path check.
        for _ in 0..20 {
            app.update();
        }
    } else {
        settle(app, cam, 2..=2);
    }
    let status = app.world().resource::<VoxelRenderStatus>();
    let raster = status.raster(cam);
    let view = status.view(cam);
    eprintln!(
        "pair,{mode},{dx},expected_partial={partial},standard={},view={view:?},raster={raster:?}",
        status.standard(cam)
    );
    assert_eq!(raster.is_some(), profile() == "ultra");
    if fallback {
        let r = view.unwrap();
        assert_eq!((r.expected, r.compute, r.indirect), (2, 2, 0), "{r:?}");
        assert!(!status.standard(cam));
        if let Some(r) = raster {
            assert_eq!(r.fallback, Some(VoxelPath::ComputeDirect));
            assert!(r.issue.is_some(), "{r:?}");
        }
    } else if let Some(r) = raster {
        assert!(r.matches_request());
        assert_eq!(r.partial, partial, "{mode} {dx}: {r:?}");
    } else {
        assert!(status.standard(cam));
        let r = view.unwrap();
        assert!(r.issue.is_none(), "{r:?}");
        assert_eq!(r.compute as usize, partial, "{mode} {dx}: {r:?}");
    }
}

#[test]
#[ignore = "supervised High or Ultra OIT overlap with unequal opacity and participating glass"]
fn oit_pair_overlap() {
    use bevy_msaa_oit::{MsaaOitDiagnostics, MsaaOitParticipant};
    assert!(matches!(profile().as_str(), "high" | "ultra"));
    let (mut app, cam, front, back) = arrange_pair(
        "soldier_cowboy_pink",
        start_configured(true, true, SIZE, true),
    );
    let handle = prepare_pair(&mut app, cam, front, back);
    let world = app.world_mut();
    let (centre, half) = bind_axis(
        world
            .resource::<Assets<VoxelModelAsset>>()
            .get(&handle)
            .unwrap(),
    );
    let eye = world.get::<Transform>(cam).unwrap().translation;
    let mut delta = eye - centre;
    delta.y -= delta.y.clamp(-half, half);
    let t = delta.length() / 200.;
    let alpha = t * t * (3. - 2. * t);
    assert!((0.1..0.5).contains(&alpha));
    world.entity_mut(cam).insert((
        VoxelCameraFade,
        VoxelCameraFadeRange::new(0., 200.).unwrap(),
    ));
    let pair = frame(&mut app, cam, "oit-pair", 2);
    let status = app.world().resource::<VoxelRenderStatus>();
    if profile() == "ultra" {
        assert_eq!(status.raster(cam).unwrap().partial, 2);
    } else {
        assert!(status.standard(cam));
        assert_eq!(status.view(cam).unwrap().compute, 2);
    }

    // Exercise the mixed pipeline on the same camera with a red foreground pane.
    let glass = panel(&mut app, cam, true);
    app.world_mut().entity_mut(glass).insert(MsaaOitParticipant);
    let mixed = frame(&mut app, cam, "oit-mixed", 2);
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        Some(Ok(()))
    );
    app.world_mut().despawn(glass);
    assert!(frame(&mut app, cam, "oit-restored", 2) == pair);

    // Both controls use the existing single-actor routes. Compare solid
    // foreground interiors so partial MSAA coverage cannot skew the oracle.
    app.world_mut().entity_mut(front).insert(Visibility::Hidden);
    let rear = frame(&mut app, cam, "oit-rear", 1);
    app.world_mut()
        .entity_mut(front)
        .insert(Visibility::Inherited);
    app.world_mut().entity_mut(back).insert(Visibility::Hidden);
    app.world_mut().entity_mut(cam).remove::<VoxelCameraFade>();
    let opaque = frame(&mut app, cam, "oit-front", 1);
    let rgb = |image: &[u8], i: usize| {
        let p = &image[i * 4..][..3];
        LinearRgba::from(Srgba::rgb_u8(p[0], p[1], p[2]))
            .to_vec4()
            .truncate()
    };
    let background = rgb(&opaque, 0);
    let mut checked = 0;
    for y in 1..599 {
        for x in 1..799 {
            let i = y * 800 + x;
            let a = rgb(&opaque, i);
            let b = rgb(&rear, i);
            if a.distance(background) < 0.1
                || b.distance(background) < 0.1
                || a.distance(b) < 0.1
                || [i - 1, i + 1, i - 800, i + 800]
                    .iter()
                    .any(|&j| rgb(&opaque, j) != a)
            {
                continue;
            }
            assert!(
                rgb(&pair, i).abs_diff_eq(b.lerp(a, alpha), 0.015),
                "overlap ({x}, {y})"
            );
            checked += 1;
        }
    }
    eprintln!("pair overlap pixels={checked}, front opacity={alpha}");
    assert!(checked > 100);
    let middle = 300 * 800 + 400;
    assert!(rgb(&mixed, middle).abs_diff_eq(rgb(&pair, middle).lerp(Vec3::X, 0.5), 0.015));
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

fn bind_axis(model: &VoxelModelAsset) -> (Vec3, f32) {
    let (lo, hi) = model
        .rest_particle_positions
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    (lo.midpoint(hi), ((hi.y - lo.y) * 0.5 - 4.).max(0.))
}

#[test]
#[ignore = "supervised moving camera regression with the installed vanilla pair"]
fn moving_fade() {
    let subject = env::var("RWR_FADE_MODEL").unwrap_or_else(|_| "soldier_cowboy_pink".into());
    let (mut app, cam, front, back) = pair_with(&subject);
    let handle = prepare_pair(&mut app, cam, front, back);
    let fixed = env::var_os("RWR_FADE_SHARED").is_some();
    if fixed {
        app.world_mut()
            .entity_mut(cam)
            .insert(VoxelCameraFadeRange::default());
    }
    let world = app.world();
    let model = world
        .resource::<Assets<VoxelModelAsset>>()
        .get(&handle)
        .unwrap();
    let (centre, axis) = bind_axis(model);
    let Projection::Perspective(lens) = world.get::<Projection>(cam).unwrap() else {
        panic!()
    };
    let near = lens.near;
    let pose = world.get::<SkeletonData>(front).unwrap();
    let tips = [0., -1., 1.].map(|side| {
        points(model, pose)
            .filter(|p| side == 0. || side * (p.y - centre.y) > axis * 0.7)
            .max_by(|a, b| a.z.total_cmp(&b.z))
            .unwrap()
    });
    eprintln!("subject {subject} centre {centre:?} axis half-length {axis} tips {tips:?}");
    let path = route(centre, tips, near);
    let distance = |eye: Vec3| {
        let mut delta = eye - centre;
        delta.y -= delta.y.clamp(-axis, axis);
        delta.length()
    };
    let out = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    for mode in ["rear", "opaque", "fade"] {
        let dir = out.join(mode);
        std::fs::create_dir(&dir).unwrap();
        let mut prior = start_pass(&mut app, cam, front, mode, path[0].eye);
        let (tx, rx) = mpsc::channel::<(usize, Vec<u8>)>();
        let mut captured = 0;
        let mut drain = || {
            for (id, bytes) in rx.try_iter() {
                std::fs::write(dir.join(format!("{id:03}.rgba")), bytes).unwrap();
                captured += 1;
            }
            captured
        };
        for (index, sample) in path.iter().enumerate() {
            let world = app.world_mut();
            world
                .entity_mut(cam)
                .insert(Transform::from_translation(sample.eye));
            world.get_mut::<AnimationPlayer>(front).unwrap().time = sample.time;
            capture(world, index, tx.clone());
            app.update();
            // Reports are published one update after the draw.
            let current = report(&app, cam).unwrap();
            assert!(
                current.complete
                    && current.generation == prior.generation
                    && current.frame > prior.frame,
                "{mode} {index} {current:?}"
            );
            prior = current;
            if mode == "fade" {
                let world = app.world();
                let status = world.resource::<VoxelRenderStatus>();
                eprintln!(
                    "report before {index}: {:?} {:?}",
                    status.raster(cam),
                    status.view(cam)
                );
                let model = world
                    .resource::<Assets<VoxelModelAsset>>()
                    .get(&handle)
                    .unwrap();
                trace(
                    index,
                    sample.eye,
                    distance(sample.eye),
                    near,
                    model,
                    world.get::<SkeletonData>(front).unwrap(),
                );
            }
            drain();
        }
        let start = Instant::now();
        while drain() < path.len() {
            assert!(start.elapsed() < Duration::from_secs(30));
            app.update();
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
    // Independent expected values for the two reference cases from Plan 41.
    let range = if !fixed && subject == "soldier_snowman" {
        [20., 40.]
    } else {
        [15., 30.]
    };
    verify_blend(&out, path.iter().map(|s| distance(s.eye)), range);
}

fn verify_blend(
    out: &std::path::Path,
    distances: impl Iterator<Item = f32>,
    [hidden, opaque_at]: [f32; 2],
) {
    // Each control is an 8-bit sRGB readback. Decode before comparing
    // the linear combination and allow for quantisation at both ends.
    let linear: [f32; 256] = std::array::from_fn(|i| {
        let x = f32::from(u8::try_from(i).unwrap()) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    let mut checked = 0;
    for (i, distance) in distances.enumerate() {
        let load = |mode: &str| std::fs::read(out.join(mode).join(format!("{i:03}.rgba"))).unwrap();
        let (rear, opaque, fade) = (load("rear"), load("opaque"), load("fade"));
        let t = ((distance - hidden) / (opaque_at - hidden)).clamp(0., 1.);
        let alpha = t * t * (3. - 2. * t);
        let mut visible = false;
        for image in [&rear, &opaque, &fade] {
            assert_eq!(image.len(), 4 * SIZE.element_product() as usize);
        }
        for start in (0..rear.len()).step_by(4) {
            for j in start..start + 3 {
                let bg = linear[usize::from(rear[j])];
                let delta = linear[usize::from(opaque[j])] - bg;
                let actual = linear[usize::from(fade[j])];
                visible |= delta.abs() > 0.1;
                assert!(
                    (actual - (bg + alpha * delta)).abs() < 0.015,
                    "frame {i} pixel {} channel {}: distance {distance}, opacity {alpha}, got {actual}",
                    j / 4,
                    j % 4
                );
            }
        }
        checked += usize::from(visible && alpha > 0.1 && alpha < 0.9);
    }
    assert!(checked > 10, "insufficient visible partial frames");
}
