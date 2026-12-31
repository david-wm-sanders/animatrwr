// Supervised Stage 3D. Keep each frozen shot on its requested Standard producer.
// Only the camera or its fade range changes. No manual surface opacity.
fn selection_fade(app: &mut App, cam: Entity, cowboy: Entity, panda: Entity) {
    use bevy_voxel_anim::{GLOW_TRIAL, VoxelCameraFade, VoxelCameraFadeRange, VoxelSelectionGlow};
    GLOW_TRIAL.store(9, std::sync::atomic::Ordering::Relaxed);
    let pilot = env::var_os("RWR_46_PILOT").is_some();
    let scratch = |app: &App| {
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .generate_allocator_report()
            .unwrap()
            .allocations
            .iter()
            .filter(|a| {
                matches!(
                    a.name.as_str(),
                    "Half-resolution selection pages" | "Selection parameters"
                )
            })
            .map(|a| a.size)
            .sum::<u64>()
    };
    let fixed_eye = app.world().get::<Transform>(cam).unwrap().translation;
    let red = VoxelSelectionGlow {
        colour: LinearRgba::new(1., 0., 0., 0.75),
        radius: 12.,
        ..default()
    };
    // The camera is always between the ends of the vertical bind capsule.
    for (scene, a, b) in [
        ("approach", Vec3::new(-9., 0., 0.), Vec3::new(9., 0., -50.)),
        ("reverse", Vec3::new(-11., 0., -50.), Vec3::new(9., 0., 0.)),
        ("near", Vec3::new(-9., 0., 0.), Vec3::new(9., 0., -50.)),
    ] {
        app.world_mut()
            .entity_mut(cowboy)
            .insert(Transform::from_translation(a));
        app.world_mut()
            .entity_mut(panda)
            .insert(Transform::from_translation(b));
        let (front, origin) = if scene == "reverse" {
            (panda, b)
        } else {
            (cowboy, a)
        };
        let world = app.world();
        let handle = &world.get::<VoxelModelRef>(front).unwrap().0;
        let model = world
            .resource::<Assets<bevy_rwr_assets::VoxelModelAsset>>()
            .get(handle)
            .unwrap();
        let (lo, hi) = model
            .rest_particle_positions
            .iter()
            .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            });
        let centre = origin + lo.midpoint(hi);
        assert!((origin.y + lo.y + 4. ..=origin.y + hi.y - 4.).contains(&fixed_eye.y));
        let distance = fixed_eye.xz().distance(centre.xz());
        let mut warm = scene == "approach";
        for (index, d) in [30.25_f32, 29.25, 26.25, 22.5, 18.75, 15.75, 14.75]
            .into_iter()
            .enumerate()
        {
            if pilot && !matches!(index, 0 | 3 | 6) {
                continue;
            }
            let moving = scene == "near";
            let (eye, range) = if moving {
                // Offset laterally to keep one side of the silhouette in view.
                (
                    centre + Vec3::new(10., 0., (d * d - 100.).sqrt()),
                    VoxelCameraFadeRange::default(),
                )
            } else {
                let shift = distance - d;
                (
                    fixed_eye,
                    VoxelCameraFadeRange::new(15. + shift, 30. + shift).unwrap(),
                )
            };
            let key = format!("{scene}-{index}");
            // At each new projection also capture matched opaque and missing controls.
            let controls = if moving && index != 0 && index != 6 {
                3
            } else {
                1
            };
            for control in 0..controls {
                let (label, limits, step) = match control {
                    0 => (key.clone(), range, index),
                    1 => (
                        format!("{key}-solid"),
                        VoxelCameraFadeRange::new(0., 1.).unwrap(),
                        0,
                    ),
                    _ => (
                        format!("{key}-gone"),
                        VoxelCameraFadeRange::new(31., 32.).unwrap(),
                        6,
                    ),
                };
                app.world_mut().entity_mut(cam).insert((
                    Transform::from_translation(eye),
                    VoxelCameraFade,
                    limits,
                ));
                let expected = if step == 6 { 1 } else { 2 };
                let partial = usize::from(step != 0 && step != 6);
                let shot = |app: &mut App, suffix: &str| {
                    frame(app, cam, &format!("{label}-{suffix}"), expected)
                };
                let off = shot(app, "off");
                assert_eq!(scratch(app), 0, "retained fields after deselection");
                let status = app.world().resource::<VoxelRenderStatus>();
                if let Some(r) = status.raster(cam) {
                    assert_eq!((r.partial, r.hidden), (partial, 2 - expected), "{label}");
                } else {
                    assert_eq!(status.view(cam).unwrap().compute, partial as u32, "{label}");
                }
                eprintln!(
                    "fade {label} eye={eye:?} range={:?} partial={partial} expected={expected}",
                    limits.distances()
                );
                let warm_up = |app: &mut App, name: &str, prev: &[u8]| {
                    (0..12)
                        .map(|i| frame(app, cam, &format!("warm-{name}-{i}"), expected))
                        .find(|v| v != prev)
                        .expect("no visible selection")
                };
                app.world_mut().entity_mut(cowboy).insert(red);
                let mut single = warm.then(|| warm_up(app, "single", &off));
                let isolate = |app: &mut App, actor: Entity, colour: &str| {
                    if step == 0 && actor == front {
                        // 0–4 foreground samples per pixel. Use the single-selection
                        // replay so tag 2 always identifies the foreground.
                        let samples = glow_samples(app, cam, &format!("{label}-{colour}"));
                        let mask: Vec<u8> = samples
                            .chunks_exact(4)
                            .map(|p| p.iter().filter(|s| s.ink == 2).count() as u8)
                            .collect();
                        assert!(mask.contains(&4));
                        let dir = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
                        std::fs::write(dir.join(format!("{label}.coverage")), mask).unwrap();
                    } else {
                        shot(app, colour);
                    }
                };
                isolate(app, cowboy, "red");
                for (colour, green) in [("cyan", 1.), ("blue", 0.)] {
                    app.world_mut()
                        .entity_mut(panda)
                        .insert(VoxelSelectionGlow {
                            colour: LinearRgba::new(0., green, 1., 0.75),
                            radius: 8.,
                            ..default()
                        });
                    if let Some(prev) = single.take() {
                        warm_up(app, "pair", &prev);
                        warm = false;
                    }
                    shot(app, &format!("pair-{colour}"));
                    if colour == "cyan" {
                        eprintln!("pair {label} selection_bytes={}", scratch(app));
                    }
                    app.world_mut()
                        .entity_mut(cowboy)
                        .remove::<VoxelSelectionGlow>();
                    isolate(app, panda, colour);
                    app.world_mut()
                        .entity_mut(panda)
                        .remove::<VoxelSelectionGlow>();
                    if colour == "cyan" {
                        app.world_mut().entity_mut(cowboy).insert(red);
                    }
                }
            }
        }
        if scene != "approach" {
            continue;
        }
        // Keep both components attached across both routing changes.
        app.world_mut().entity_mut(cowboy).insert(red);
        app.world_mut()
            .entity_mut(panda)
            .insert(VoxelSelectionGlow {
                colour: LinearRgba::new(0., 1., 1., 0.75),
                radius: 8.,
                ..default()
            });
        let set = |app: &mut App, d| {
            let lo = distance - d + 15.;
            app.world_mut()
                .entity_mut(cam)
                .insert(VoxelCameraFadeRange::new(lo, lo + 15.).unwrap());
        };
        let dir = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
        for (step, d) in [(6, 14.75), (3, 22.5), (0, 30.25)] {
            set(app, d);
            let returning = frame(
                app,
                cam,
                &format!("return-{step}"),
                if step == 6 { 1 } else { 2 },
            );
            let original =
                std::fs::read(dir.join(format!("approach-{step}-pair-cyan.rgba"))).unwrap();
            assert!(
                original == returning,
                "owner or field changed at step {step}"
            );
        }
        // Exercise ordinary source-over too, without the trial blend.
        GLOW_TRIAL.store(0, std::sync::atomic::Ordering::Relaxed);
        for (step, d) in [(0, 30.25), (3, 22.5), (6, 14.75)] {
            set(app, d);
            frame(
                app,
                cam,
                &format!("ordinary-{step}"),
                if step == 6 { 1 } else { 2 },
            );
        }
        set(app, 22.5);
        let wall = panel(app, cam, false);
        app.world_mut()
            .get_mut::<Transform>(wall)
            .unwrap()
            .rotate_local_z(0.23);
        assert!((0..12).any(|i| {
            let pixels = frame(app, cam, &format!("warm-wall-{i}"), 2);
            let centre = (300 * 800 + 400) * 4;
            pixels[centre..centre + 4] == [0, 255, 0, 255]
        }));
        let paired = frame(app, cam, "wall-on", 2);
        for id in [cowboy, panda] {
            app.world_mut()
                .entity_mut(id)
                .remove::<VoxelSelectionGlow>();
        }
        let plain = frame(app, cam, "wall-off", 2);
        let mut blocked = 0;
        for (a, b) in plain.chunks_exact(4).zip(paired.chunks_exact(4)) {
            if a == [0, 255, 0, 255] {
                assert_eq!(a, b);
                blocked += 1;
            }
        }
        assert!(blocked > 1000 && paired != plain);
        app.world_mut().despawn(wall);
        app.world_mut().entity_mut(panda).insert(Visibility::Hidden);
        let plain = frame(app, cam, "solo-off", 1);
        app.world_mut().entity_mut(cowboy).insert(red);
        let half = frame(app, cam, "solo-half", 1);
        let status = app.world().resource::<VoxelRenderStatus>();
        if let Some(r) = status.raster(cam) {
            assert_eq!(r.partial, 1);
        } else {
            assert_eq!(status.view(cam).unwrap().compute, 1);
        }
        assert!(half != plain, "solo fade lost its selection");
        set(app, 30.25);
        frame(app, cam, "solo-full", 1);
        app.world_mut()
            .entity_mut(cowboy)
            .remove::<VoxelSelectionGlow>();
        frame(app, cam, "solo-standard", 1);
        assert_eq!(scratch(app), 0);
        app.world_mut()
            .entity_mut(panda)
            .insert(Visibility::Inherited);
        GLOW_TRIAL.store(9, std::sync::atomic::Ordering::Relaxed);
    }
}
