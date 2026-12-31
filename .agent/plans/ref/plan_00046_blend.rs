// Plan 46, Stage 3C.3. Include next to the capture fixture with the trial patch.
fn selection_blends(app: &mut App, cam: Entity, cowboy: Entity, panda: Entity) {
    use bevy_voxel_anim::{GLOW_TRIAL, VoxelSelectionGlow};
    let Projection::Perspective(projection) = app.world().get::<Projection>(cam).unwrap() else {
        panic!("depth trial requires reverse-Z perspective");
    };
    eprintln!(
        "3C.3 near={} cowboy_first={}",
        projection.near,
        cowboy < panda
    );
    let red = VoxelSelectionGlow {
        colour: LinearRgba::new(1., 0., 0., 0.75),
        radius: 12.,
        ..default()
    };
    let pilot = env::var_os("RWR_46_PILOT").is_some();
    let footprint = env::var_os("RWR_46_FOOTPRINT").is_some();
    // A complete Standard frame can precede compilation of the lazy glow
    // pipelines. Require a visible change for each before recording controls.
    let warm = |app: &mut App, label: &str, previous: &[u8]| {
        for attempt in 0..8 {
            if frame(app, cam, &format!("warm-{label}-{attempt}"), 2) != previous {
                return;
            }
        }
        panic!("no visible {label} selection after warm-up");
    };
    let mut first = true;
    for (scene, x, z, u, w) in [
        ("cross-1", 0., 0., 0., -50.),
        ("cross-0", -9., 0., 9., -50.),
        ("cross-2", 9., 0., -9., -50.),
        ("panda", -11., -50., 9., 0.),
        ("level", -11., 0., 11., 0.),
        ("near", -11., 0.1, 11., 0.),
        ("far", -11., -0.1, 11., 0.),
    ] {
        if pilot && footprint && scene != "level" {
            continue;
        }
        app.world_mut()
            .entity_mut(cowboy)
            .insert(Transform::from_xyz(x, 0., z));
        app.world_mut()
            .entity_mut(panda)
            .insert(Transform::from_xyz(u, 0., w));
        let capture = |app: &mut App, name: &str, trial| {
            GLOW_TRIAL.store(trial, std::sync::atomic::Ordering::Relaxed);
            frame(app, cam, &format!("{scene}-{name}"), 2)
        };
        let off = capture(app, "off", 0);
        app.world_mut().entity_mut(cowboy).insert(red);
        if first {
            warm(app, "single", &off);
        }
        let single = capture(app, "red", if footprint { 9 } else { 2 });
        assert!(single != off, "missing cowboy glow in {scene}");
        for (name, green) in [("cyan", 1.), ("blue", 0.)] {
            let glow = VoxelSelectionGlow {
                colour: LinearRgba::new(0., green, 1., 0.75),
                radius: 8.,
                ..default()
            };
            app.world_mut().entity_mut(panda).insert(glow);
            if first {
                warm(app, "pair", &single);
                first = false;
            }
            let methods: &[(&str, u32)] = if footprint {
                &[
                    ("weighted", 2),
                    ("mask", 6),
                    ("combined", 7),
                    ("wide", 8),
                    ("wide-combined", 9),
                ]
            } else {
                &[("over", 0), ("winner", 1), ("weighted", 2)]
            };
            let pairs: Vec<_> = methods
                .iter()
                .map(|&(rule, id)| capture(app, &format!("{name}-{rule}"), id))
                .collect();
            assert!(pairs.iter().all(|pair| *pair != off && *pair != single));
            if scene == "cross-1" {
                for (rule, id) in [("minus", 3), ("tie", 4), ("plus", 5)] {
                    if footprint {
                        for (width, method) in [("combined", 7), ("wide-combined", 9)] {
                            capture(
                                app,
                                &format!("{name}-{width}-{rule}"),
                                method + ((id - 2) << 4),
                            );
                        }
                    } else {
                        capture(app, &format!("{name}-{rule}"), id);
                    }
                }
            }
            app.world_mut()
                .entity_mut(cowboy)
                .remove::<VoxelSelectionGlow>();
            capture(app, name, if footprint { 9 } else { 2 });
            app.world_mut().entity_mut(cowboy).insert(red);
            if scene == "cross-1" || scene == "panda" {
                for (&(rule, id), expected) in methods.iter().zip(pairs) {
                    let actual = capture(app, &format!("{name}-{rule}-reverse"), id);
                    assert!(
                        actual == expected,
                        "insertion order changed {scene} {name} {rule}"
                    );
                }
            }
            app.world_mut()
                .entity_mut(panda)
                .remove::<VoxelSelectionGlow>();
        }
        app.world_mut()
            .entity_mut(cowboy)
            .remove::<VoxelSelectionGlow>();
        if pilot {
            break;
        }
    }
}
