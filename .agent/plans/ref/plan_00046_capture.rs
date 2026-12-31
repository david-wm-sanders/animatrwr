// Plan 46 visual fixture. Include temporarily from viewer/tests/offscreen/colour/raster.rs.
// Stage 3A also reserves 12 px beyond the radius in glow::region for all three kernels.
// Override only the lazy selection shader before the first selected actor.
fn selection_kernel(app: &App, taps: u32) {
    let (weights, divisor) = match taps {
        5 => ("1.,4.,6.,4.,1.", 16),
        7 => return,
        9 => ("1.,8.,28.,56.,70.,56.,28.,8.,1.", 256),
        _ => panic!("expected 5, 7 or 9 taps"),
    };
    let radius = taps / 2;
    let mut shader = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/crates/bevy_voxel_anim/src/shaders/raster/selection.wesl"
    ))
    .to_owned();
    for (before, after) in [
        (
            "var i = -3; i <= 3;",
            format!("var i = -{radius}; i <= {radius};"),
        ),
        (
            "array<f32,7>(1.,6.,15.,20.,15.,6.,1.)[i+3]",
            format!("array<f32,{taps}>({weights})[i+{radius}]"),
        ),
        ("sum/64.", format!("sum/{divisor}.")),
    ] {
        assert_eq!(shader.matches(before).count(), 1, "{before}");
        shader = shader.replace(before, &after);
    }
    let path = std::path::Path::new("bevy_voxel_anim/shaders/raster/selection.wesl");
    app.world()
        .resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>()
        .insert_asset(path.to_owned(), path, shader.into_bytes());
}

#[test]
#[ignore = "supervised Plan 46 visual references with vanilla"]
fn outline_selection_reference() {
    let (mut app, cam) = host(true);
    let taps = env::var("RWR_46_TAPS")
        .ok()
        .map(|s| s.parse::<u32>().unwrap());
    if let Some(n) = taps {
        eprintln!("selection kernel {n} taps");
        selection_kernel(&app, n);
    }
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    app.world_mut().write_message(ToggleGrid);
    for _ in 0..20 {
        app.update();
    }
    let w = app.world_mut();
    let full = *w.get::<Transform>(cam).unwrap();
    let catalog = w.resource::<LoadedCatalog>();
    let count = catalog.models.len();
    let [pink, bear] = ["soldier_cowboy_pink", "costume_panda"].map(|key| {
        catalog
            .models
            .iter()
            .find(|(name, _)| name == key)
            .unwrap()
            .1
            .id()
    });
    let mut actors = Vec::new();
    for (id, model, tr, mut player) in w
        .query::<(Entity, &VoxelModelRef, &Transform, &mut AnimationPlayer)>()
        .iter_mut(w)
    {
        player.clip_name = "running".into();
        player.time = 0.2;
        player.playing = false;
        actors.push((id, model.0.id(), *tr));
    }
    assert_eq!(actors.len(), count);
    let near = Transform::from_xyz(0., 27.5, 102.);
    if env::var_os("RWR_46_PAIR").is_some() {
        app.world_mut().entity_mut(cam).insert(near);
        app.world_mut().resource_mut::<ClearColor>().0 = Color::srgb_u8(33, 35, 44);
        let cowboy = actors.iter().find(|a| a.1 == pink).unwrap().0;
        let panda = actors.iter().find(|a| a.1 == bear).unwrap().0;
        for (entity, _, _) in actors {
            if entity != cowboy && entity != panda {
                app.world_mut()
                    .entity_mut(entity)
                    .insert(Visibility::Hidden);
            }
        }
        selection_pair(&mut app, cam, cowboy, panda);
        gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
        return;
    }
    eprintln!(
        "reference projection {:?} near {near:?} grid {full:?} actors {count}",
        w.get::<Projection>(cam)
    );
    for (bg, clear) in [
        ("dark", Color::srgb_u8(33, 35, 44)),
        ("light", Color::srgb_u8(239, 235, 222)),
    ] {
        app.world_mut().resource_mut::<ClearColor>().0 = clear;
        for (name, expected) in [
            ("cowboy", 1),
            ("panda", 1),
            ("pair", 2),
            ("front", 1),
            ("rear", 1),
            ("grid", count),
            ("others", count - 1),
        ] {
            if taps.is_some() && matches!(name, "others" | "front" | "rear") {
                continue;
            }
            let grid = name == "grid" || name == "others";
            app.world_mut()
                .entity_mut(cam)
                .insert(if grid { full } else { near });
            for &(entity, model, original) in &actors {
                let visible = match name {
                    "cowboy" | "front" => model == pink,
                    "panda" | "rear" => model == bear,
                    "pair" => model == pink || model == bear,
                    "grid" => true,
                    _ => model != pink,
                };
                let transform = match name {
                    "pair" | "front" | "rear" if model == pink => Transform::from_xyz(-9., 0., 0.),
                    "pair" | "front" | "rear" => Transform::from_xyz(10., 0., -34.),
                    _ if grid => original,
                    _ => Transform::IDENTITY,
                };
                app.world_mut().entity_mut(entity).insert((
                    transform,
                    if visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ));
                if model == pink && name == "grid" {
                    eprintln!("grid selected {transform:?}");
                }
            }
            if (taps.is_some() || env::var_os("RWR_46_GLOW").is_some()) && name != "others" {
                use bevy_voxel_anim::VoxelSelectionGlow;
                let key = if matches!(name, "pair" | "panda" | "rear") {
                    bear
                } else {
                    pink
                };
                let selected = actors.iter().find(|a| a.1 == key).unwrap().0;
                let mut samples = vec![];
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
                for (suffix, blur) in [("raw", false), ("blur", true)] {
                    if taps.is_some() && !blur {
                        continue;
                    }
                    app.world_mut()
                        .entity_mut(selected)
                        .insert(VoxelSelectionGlow {
                            radius: if grid { 6. } else { 12. },
                            blur,
                            ..default()
                        });
                    samples.push(frame(
                        &mut app,
                        cam,
                        &format!("{name}-{bg}-{suffix}"),
                        expected,
                    ));
                }
                let live = scratch(&app);
                app.world_mut()
                    .entity_mut(selected)
                    .remove::<VoxelSelectionGlow>();
                let restored = frame(&mut app, cam, &format!("{name}-{bg}"), expected);
                eprintln!(
                    "selection {name}-{bg} live={live} released={}",
                    scratch(&app)
                );
                assert_eq!(scratch(&app), 0);
                assert!(
                    samples.iter().all(|pixels| *pixels != restored),
                    "{name}: missing glow"
                );
                if taps.is_none() {
                    assert!(samples[0] != samples[1], "{name}: no blur difference");
                }
            } else {
                frame(&mut app, cam, &format!("{name}-{bg}"), expected);
            }
            if env::var_os("RWR_46_PILOT").is_some() {
                gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
                return;
            }
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}

// Keep both bodies in the frame for each single-owner control.
fn selection_pair(app: &mut App, cam: Entity, cowboy: Entity, panda: Entity) {
    use bevy_voxel_anim::VoxelSelectionGlow;
    let red = VoxelSelectionGlow {
        colour: LinearRgba::new(1., 0., 0., 0.75),
        radius: 12.,
        ..default()
    };
    let cyan = VoxelSelectionGlow {
        colour: LinearRgba::new(0., 1., 1., 0.75),
        radius: 8.,
        ..default()
    };
    if env::var_os("RWR_46_PALETTE").is_some() {
        // Repeat 3C.1's frozen crossing, changing only the panda's green channel.
        let blue = VoxelSelectionGlow {
            colour: LinearRgba::new(0., 0., 1., 0.75),
            ..cyan
        };
        for (i, x) in [-9., 0., 9.].into_iter().enumerate() {
            if i != 1 && env::var_os("RWR_46_PILOT").is_some() {
                continue;
            }
            app.world_mut()
                .entity_mut(cowboy)
                .insert(Transform::from_xyz(x, 0., 0.));
            app.world_mut()
                .entity_mut(panda)
                .insert(Transform::from_xyz(-x, 0., -50.));
            let shot = |app: &mut App, state: &str| {
                frame(app, cam, &format!("cross-{i}-{state}"), 2);
            };
            shot(app, "off");
            app.world_mut().entity_mut(cowboy).insert(red);
            shot(app, "red");
            for (name, glow) in [("cyan", cyan), ("blue", blue)] {
                app.world_mut().entity_mut(panda).insert(glow);
                shot(app, &format!("red-{name}"));
                app.world_mut()
                    .entity_mut(cowboy)
                    .remove::<VoxelSelectionGlow>();
                shot(app, name);
                app.world_mut().entity_mut(cowboy).insert(red);
            }
            app.world_mut()
                .entity_mut(cowboy)
                .remove::<VoxelSelectionGlow>();
            app.world_mut()
                .entity_mut(panda)
                .remove::<VoxelSelectionGlow>();
        }
        return;
    }
    for (scene, (x, z), (u, w)) in [
        ("cowboy", (-9., 0.), (11., -50.)),
        ("panda", (-11., -50.), (9., 0.)),
        ("apart", (-28., 0.), (28., 0.)),
        ("edge", (-52., 0.), (-46., -50.)),
    ] {
        app.world_mut()
            .entity_mut(cowboy)
            .insert(Transform::from_xyz(x, 0., z));
        app.world_mut()
            .entity_mut(panda)
            .insert(Transform::from_xyz(u, 0., w));
        let standard = frame(app, cam, &format!("{scene}-off"), 2);
        app.world_mut().entity_mut(cowboy).insert(red);
        let a = frame(app, cam, &format!("{scene}-red"), 2);
        app.world_mut().entity_mut(panda).insert(cyan);
        let pair = frame(app, cam, &format!("{scene}-both"), 2);
        app.world_mut()
            .entity_mut(cowboy)
            .remove::<VoxelSelectionGlow>();
        let b = frame(app, cam, &format!("{scene}-cyan"), 2);
        assert!(standard != a && standard != b && a != pair && b != pair);
        app.world_mut().entity_mut(cowboy).insert(red);
        assert!(pair == frame(app, cam, &format!("{scene}-reverse"), 2));
        app.world_mut()
            .entity_mut(panda)
            .remove::<VoxelSelectionGlow>();
        assert!(a == frame(app, cam, &format!("{scene}-again"), 2));
        app.world_mut()
            .entity_mut(cowboy)
            .remove::<VoxelSelectionGlow>();
        assert!(standard == frame(app, cam, &format!("{scene}-restored"), 2));
        if env::var_os("RWR_46_PILOT").is_some() {
            break;
        }
    }
}
