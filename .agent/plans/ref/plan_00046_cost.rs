// Include in src/plugins/viewer/tests/offscreen/colour/raster.rs on both revisions.
// Each process uses one resolution. GPU admission and completion are provided by start_sized.
#[test]
#[ignore = "Plan 46 supervised Standard versus disabled selection"]
fn selection_cost_reference() {
    let size = match env::var("RWR_46_SIZE").unwrap().as_str() {
        "hd" => HD,
        "uhd" => UVec2::new(3840, 2160),
        _ => panic!("unknown resolution"),
    };
    let (mut app, cam) = start_sized(true, true, size);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    let total = app.world().resource::<LoadedCatalog>().models.len();
    for (scene, count) in [("single", 1), ("full", total)] {
        if scene == "single" {
            app.world_mut()
                .entity_mut(cam)
                .insert(Transform::from_xyz(0., 27.5, 90.));
        } else {
            app.world_mut().write_message(ToggleGrid);
        }
        let expected = count..=count;
        settle(&mut app, cam, expected.clone());
        for playing in [true, false] {
            let world = app.world_mut();
            for mut player in world.query::<&mut AnimationPlayer>().iter_mut(world) {
                player.time = 0.2;
                player.playing = playing;
            }
            intervals(&mut app, cam, scene, playing, &expected);
            let report = app
                .world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .generate_allocator_report()
                .unwrap();
            let scratch: u64 = report
                .allocations
                .iter()
                .filter(|a| {
                    matches!(
                        a.name.as_str(),
                        "Half-resolution selection pages" | "Selection parameters"
                    )
                })
                .map(|a| a.size)
                .sum();
            eprintln!("glow-bytes,{scene},{playing},{scratch}");
            assert_eq!(scratch, 0);
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}
