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
