// Include alongside mod sweep in the offscreen viewer's colour/raster.rs.
#[test]
#[ignore = "Plan 46 supervised selection radius comparison with vanilla"]
fn selection_radius_reference() {
    use bevy_voxel_anim::VoxelSelectionGlow;

    let (mut app, cam) = host(true);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    app.world_mut().write_message(ToggleGrid);
    for _ in 0..20 {
        app.update();
    }
    let w = app.world_mut();
    let full = *w.get::<Transform>(cam).unwrap();
    let Projection::Perspective(perspective) = w.get::<Projection>(cam).unwrap() else {
        panic!("expected perspective");
    };
    let focal = 300. / (0.5 * perspective.fov).tan();
    let models = &w.resource::<LoadedCatalog>().models;
    let count = models.len();
    let pink = models
        .iter()
        .find(|(name, _)| name == "soldier_cowboy_pink")
        .unwrap()
        .1
        .id();
    let mut selected = None;
    for (id, model, tr, mut player) in w
        .query::<(Entity, &VoxelModelRef, &Transform, &mut AnimationPlayer)>()
        .iter_mut(w)
    {
        player.clip_name = "running".into();
        player.time = 0.2;
        player.playing = false;
        if model.0.id() == pink {
            selected = Some((id, tr.transform_point(Vec3::new(0., 28., 0.))));
        }
    }
    let (actor, centre) = selected.unwrap();
    let ray = full.translation - centre;
    for (bg, clear) in [
        ("dark", Color::srgb_u8(33, 35, 44)),
        ("light", Color::srgb_u8(239, 235, 222)),
    ] {
        app.world_mut().resource_mut::<ClearColor>().0 = clear;
        for zoom in [1, 2, 3, 4, 6, 8, 12] {
            let mut camera = full;
            if zoom != 1 {
                camera.translation = centre + ray / zoom as f32;
            }
            app.world_mut().entity_mut(cam).insert(camera);
            let expected = settle(&mut app, cam, 1..=count).expected;
            if zoom == 1 {
                assert_eq!(expected, count);
            }
            let scale = focal / (centre - camera.translation).dot(*camera.forward());
            let t = ((scale - 0.5) / 2.).clamp(0., 1.);
            let blend = t * t * (3. - 2. * t);
            eprintln!("zoom={zoom} px_per_unit={scale} near_fraction={blend}");
            let name = format!("{bg}-{zoom}");
            let plain = frame(&mut app, cam, &format!("{name}-off"), expected);
            let mut previous = None;
            for far in [4, 5, 6] {
                let radius = far as f32 + (12 - far) as f32 * blend;
                app.world_mut()
                    .entity_mut(actor)
                    .insert(VoxelSelectionGlow {
                        radius,
                        ..default()
                    });
                let rgba = frame(&mut app, cam, &format!("{name}-{far}"), expected);
                assert!(rgba != plain, "missing glow {name}");
                if let Some(last) = previous {
                    assert_eq!(last == rgba, blend == 1., "{name} radius {radius}");
                }
                previous = Some(rgba);
            }
            app.world_mut()
                .entity_mut(actor)
                .remove::<VoxelSelectionGlow>();
            if env::var_os("RWR_46_PILOT").is_some() {
                gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
                return;
            }
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}
