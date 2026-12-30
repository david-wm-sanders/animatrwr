// Plan 46 visual fixture. Include temporarily from viewer/tests/offscreen/colour/raster.rs.
#[test]
#[ignore = "supervised Plan 46 visual references with vanilla"]
fn outline_selection_reference() {
    let (mut app, cam) = host(true);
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
            frame(&mut app, cam, &format!("{name}-{bg}"), expected);
            if env::var_os("RWR_46_PILOT").is_some() {
                gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
                return;
            }
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}
