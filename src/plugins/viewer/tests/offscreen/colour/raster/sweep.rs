//! Drive the real LAB BENCH camera once per update. The opaque and rear-only
//! replays isolate changes of visible geometry from changes of opacity.
use super::*;
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::VoxelCameraFade;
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
        world.entity_mut(cam).insert(VoxelCameraFade);
    }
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
#[ignore = "supervised moving camera regression with the installed vanilla pair"]
fn moving_fade() {
    let subject = env::var("RWR_FADE_MODEL").unwrap_or_else(|_| "soldier_cowboy_pink".into());
    let (mut app, cam, front, back) = pair_with(&subject);
    let handle = prepare_pair(&mut app, cam, front, back);
    let world = app.world();
    let model = world
        .resource::<Assets<VoxelModelAsset>>()
        .get(&handle)
        .unwrap();
    let (lo, hi) = model
        .rest_particle_positions
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    let centre = lo.midpoint(hi);
    let axis = ((hi.y - lo.y) * 0.5 - 4.).max(0.);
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
    verify_blend(&out, path.iter().map(|s| distance(s.eye)));
}

fn verify_blend(out: &std::path::Path, distances: impl Iterator<Item = f32>) {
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
        let t = ((distance - 15.) / 15.).clamp(0., 1.);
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
