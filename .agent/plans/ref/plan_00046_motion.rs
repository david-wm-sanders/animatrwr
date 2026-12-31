// 3E. Keep the same frozen running pose and 4x camera as 3D.
// Request one screenshot per update. Associate each asynchronous reply with
// the request that created it, even if the driver delivers them out of order.
fn selection_motion(app: &mut App, cam: Entity, cowboy: Entity, panda: Entity) {
    use bevy_voxel_anim::{GLOW_TRIAL, VoxelSelectionGlow};
    use std::sync::atomic::Ordering;

    let pilot = env::var_os("RWR_46_PILOT").is_some();
    let dir = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
    let count = if pilot { 4 } else { 30 };
    let red = VoxelSelectionGlow {
        radius: 12.,
        colour: LinearRgba::new(1., 0., 0., 0.75),
        ..default()
    };
    let cyan = VoxelSelectionGlow {
        radius: 8.,
        colour: LinearRgba::new(0., 1., 1., 0.75),
        ..default()
    };
    let pose = |app: &mut App, scene: &str, k: usize, active: bool| {
        let t = k as f32 / count as f32;
        let ease = t * t * (3. - 2. * t);
        let x = if scene == "cross" {
            -9. + 18. * ease
        } else {
            -9.
        };
        let pan = if scene == "pan" { 2. * t } else { 0. };
        let mut a = red;
        let mut b = cyan;
        match scene {
            "pulse" => {
                a.radius = 6. + 10. * ease;
                a.colour.alpha = 0.3 + 0.65 * ease;
            }
            "colour" => {
                a.colour.green = 0.65 * ease;
                b.colour.green = 1. - ease;
            }
            _ => {}
        }
        app.world_mut()
            .entity_mut(cam)
            .insert(Transform::from_xyz(pan, 27.5, 102.));
        for (id, tr, glow) in [
            (cowboy, Transform::from_xyz(x, 0., 0.), a),
            (panda, Transform::from_xyz(-x, 0., -50.), b),
        ] {
            let mut root = app.world_mut().entity_mut(id);
            root.insert(tr);
            if active {
                root.insert(glow);
            } else {
                root.remove::<VoxelSelectionGlow>();
            }
        }
    };

    // Warm both selection pipeline variants before measuring transitions.
    pose(app, "pan", 0, false);
    let mut prev = frame(app, cam, "approach-0-off", 2);
    GLOW_TRIAL.store(9, Ordering::Relaxed);
    for (id, style, name) in [(cowboy, red, "red"), (panda, cyan, "pair-cyan")] {
        app.world_mut().entity_mut(id).insert(style);
        prev = (0..12)
            .map(|i| frame(app, cam, &format!("warm-{name}-{i}"), 2))
            .find(|bytes| *bytes != prev)
            .expect("missing selection");
        assert!(prev == frame(app, cam, &format!("approach-0-{name}"), 2));
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let capture = |app: &mut App, name: String| {
        let shot = camera_shot(app.world_mut());
        let reply = tx.clone();
        app.world_mut()
            .spawn(shot)
            .observe(move |event: On<ScreenshotCaptured>| {
                reply
                    .send((name.clone(), event.image.data.clone().unwrap()))
                    .unwrap();
            });
        app.update();
    };
    let collect = |app: &mut App, n: usize| {
        let mut images = std::collections::BTreeMap::new();
        for _ in 0..120 {
            for (name, data) in rx.try_iter() {
                assert_eq!(data.len(), 800 * 600 * 4);
                assert!(images.insert(name, data).is_none());
            }
            if images.len() == n {
                return images;
            }
            app.update();
        }
        panic!("received {} of {n} frames", images.len());
    };
    for (method, trial) in [("standard", 0), ("ordinary", 0), ("wide", 9)] {
        GLOW_TRIAL.store(trial, Ordering::Relaxed);
        for scene in ["pulse", "colour", "cross", "pan"] {
            let set = |app: &mut App, k| pose(app, scene, k, method != "standard");
            set(app, 0);
            let mut last = settle(app, cam, 2..=2);
            for side in ["out", "back"] {
                for step in 0..=count {
                    let k = if side == "out" { step } else { count - step };
                    set(app, k);
                    capture(app, format!("{side}-{k}"));
                    let now = report(app, cam).unwrap();
                    assert!(
                        now.complete && now.expected == 2 && now.frame > last.frame,
                        "{now:?}"
                    );
                    last = now;
                }
            }
            let images = collect(app, 2 * (count + 1));
            for k in 0..=count {
                let pixels = &images[&format!("out-{k}")];
                let key = format!("{scene}-{method}-{k:02}");
                assert!(
                    *pixels == images[&format!("back-{k}")],
                    "history dependent {key}"
                );
                std::fs::write(dir.join(format!("{key}.rgba")), pixels).unwrap();
            }
            eprintln!("{scene} {method} {} matched reverse states", count + 1);
        }
    }

    // One immediate update per event, followed by independent settled checks.
    pose(app, "pan", 0, true);
    settle(app, cam, 2..=2);
    capture(app, "both".into());
    app.world_mut()
        .entity_mut(cowboy)
        .remove::<VoxelSelectionGlow>();
    capture(app, "rear".into());
    app.world_mut().entity_mut(cowboy).insert(red);
    app.world_mut()
        .entity_mut(panda)
        .remove::<VoxelSelectionGlow>();
    capture(app, "front".into());
    app.world_mut()
        .entity_mut(cowboy)
        .remove::<VoxelSelectionGlow>();
    capture(app, "off".into());
    pose(app, "pan", 0, true);
    capture(app, "restored".into());
    app.world_mut().despawn(cowboy);
    capture(app, "despawn".into());
    app.world_mut()
        .entity_mut(panda)
        .remove::<VoxelSelectionGlow>();
    capture(app, "clear".into());
    let images = collect(app, 7);
    for (name, pixels) in &images {
        std::fs::write(dir.join(format!("event-{name}.rgba")), pixels).unwrap();
    }
    assert!(images["clear"] == frame(app, cam, "settled-clear", 1));
    let allocated = app
        .world()
        .resource::<RenderDevice>()
        .wgpu_device()
        .generate_allocator_report()
        .unwrap();
    assert!(!allocated.allocations.iter().any(|a| matches!(
        a.name.as_str(),
        "Half-resolution selection pages" | "Selection parameters"
    )));
    app.world_mut().entity_mut(panda).insert(cyan);
    assert!(images["despawn"] == frame(app, cam, "settled-despawn", 1));
    assert!(images["both"] == images["restored"] && images["both"] == prev);
    eprintln!("motion lifecycle complete, no retained selection allocations");
}
