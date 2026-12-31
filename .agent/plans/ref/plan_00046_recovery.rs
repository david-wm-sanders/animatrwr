// Plan 46 6C. A frozen, offline bound estimates the upside of tighter
// presentation scissors. This readback is never part of a timed update.
fn bounds46(scene: &str, size: UVec2) -> (Vec<u8>, Vec<u8>) {
    let dir = PathBuf::from(env::var_os("RWR_46_REFERENCE").unwrap());
    let read = |mode: &str| std::fs::read(dir.join(format!("{scene}-{mode}.rgba"))).unwrap();
    let (off, pair) = (read("off"), read("pair"));
    assert_eq!(off.len(), size.x as usize * size.y as usize * 4);
    assert_eq!(off.len(), pair.len());
    let mut lo = size;
    let mut hi = UVec2::ZERO;
    for (i, (a, b)) in off.chunks_exact(4).zip(pair.chunks_exact(4)).enumerate() {
        if a != b {
            let p = UVec2::new(i as u32 % size.x, i as u32 / size.x);
            lo = lo.min(p);
            hi = hi.max(p + 1);
        }
    }
    assert!(lo.cmplt(hi).all());
    let min = lo.saturating_sub(UVec2::splat(4));
    let max = (hi + 4).min(size);
    let word = [min.x, min.y, max.x, max.y]
        .into_iter()
        .rev()
        .fold(0u64, |w, x| (w << 16) | u64::from(x));
    bevy_voxel_anim::probe46::RECT.store(word, std::sync::atomic::Ordering::Relaxed);
    (off, pair)
}

#[test]
#[ignore = "supervised selection recovery and page lifetime"]
fn selection_lifetime() {
    use bevy_voxel_anim::{GLOW_COUNT, VoxelSelectionGlow, probe46::*};
    use std::sync::atomic::Ordering::Relaxed;
    let (mut app, cam) = start_view(true, false);
    let w = app.world_mut();
    w.resource_mut::<AnimationViewer>().show_ui = false;
    let subject = w
        .query_filtered::<Entity, With<AnimationPlayer>>()
        .single(w)
        .unwrap();
    let glow = VoxelSelectionGlow::default();
    let storage = |app: &App| {
        let memory = app
            .world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .generate_allocator_report()
            .unwrap();
        let fields = memory
            .allocations
            .iter()
            .filter(|a| a.name == "Half-resolution selection pages")
            .collect::<Vec<_>>();
        assert_eq!(
            fields.len(),
            memory
                .allocations
                .iter()
                .filter(|a| a.name == "Selection parameters")
                .count()
        );
        fields.iter().map(|a| a.size).sum::<u64>()
    };
    let state = |app: &mut App, name: &str, active: bool| {
        settle(app, cam, 1..=1);
        for _ in 0..90 {
            GLOW_COUNT.store(0, Relaxed);
            app.update();
            if GLOW_COUNT.load(Relaxed) == u32::from(active) && (storage(app) > 0) == active {
                let r = report(app, cam).unwrap();
                assert!(r.complete && r.expected == 1);
                eprintln!(
                    "life,{name},{},{},{},{}",
                    ALLOCS.load(Relaxed),
                    storage(app),
                    AREA.swap(0, Relaxed),
                    GROUPS.swap(0, Relaxed)
                );
                return;
            }
        }
        panic!("selection failed to settle: {name}");
    };
    let at = |distance| Transform::from_xyz(0., 27.5, distance);
    app.world_mut().entity_mut(cam).insert(at(110.));
    state(&mut app, "empty", false);
    let plain = frame(&mut app, cam, "plain", 1);
    app.world_mut().entity_mut(subject).insert(glow);
    state(&mut app, "initial", true);
    let before = frame(&mut app, cam, "glow", 1);
    assert!(before != plain);
    let base = ALLOCS.load(Relaxed);
    let mut max_groups = 0;
    for i in 0..48 {
        let t = (i as f32 / 47.) * std::f32::consts::PI;
        app.world_mut()
            .entity_mut(cam)
            .insert(at(110. + t.sin() * 220.));
        GROUPS.store(0, Relaxed);
        AREA.store(0, Relaxed);
        GLOW_COUNT.store(0, Relaxed);
        app.update();
        assert_eq!(GLOW_COUNT.load(Relaxed), 1);
        let groups = GROUPS.load(Relaxed);
        assert!((1..=SIZE.x.div_ceil(16) * SIZE.y.div_ceil(16)).contains(&groups));
        assert!(AREA.load(Relaxed) <= SIZE.x * SIZE.y);
        max_groups = max_groups.max(groups);
    }
    app.world_mut().entity_mut(cam).insert(at(110.));
    state(&mut app, "motion", true);
    eprintln!(
        "motion,allocations={},max_groups={max_groups}",
        ALLOCS.load(Relaxed) - base
    );
    assert_eq!(before, frame(&mut app, cam, "returned", 1));
    for size in [UVec2::new(641, 479), UVec2::new(1280, 720), SIZE] {
        resize(&mut app, cam, size);
        state(&mut app, "resize", true);
    }
    gpu_benchmark::supervision::admit_timing(&mut app, "selection-lifetime").unwrap();
    gpu_benchmark::supervision::boundary(&mut app, "before").unwrap();
    assert_eq!(before, frame(&mut app, cam, "resized", 1));
    MODE.store(3, Relaxed);
    state(&mut app, "denied", false);
    assert_eq!(plain, frame(&mut app, cam, "denied", 1));
    MODE.store(0, Relaxed);
    state(&mut app, "recovered", true);
    assert_eq!(before, frame(&mut app, cam, "recovered", 1));
    for _ in 0..4 {
        app.world_mut()
            .entity_mut(subject)
            .remove::<VoxelSelectionGlow>();
        state(&mut app, "off", false);
        app.world_mut().entity_mut(subject).insert(glow);
        state(&mut app, "on", true);
    }
    app.world_mut().despawn(cam);
    for _ in 0..24 {
        app.update();
    }
    assert_eq!(storage(&app), 0);
    eprintln!("camera removed, no selection storage");
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}
