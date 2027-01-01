//! Plan 41. Separate the first close frame from steady timings and readbacks.
use super::*;
use gpu_benchmark::supervision;

#[test]
#[ignore = "supervised release viewer with the vanilla snowman and panda"]
fn forward_reach() {
    let case = env::var("RWR_GPU_CASE").unwrap();
    let (mode, sample) = case.split_once('-').unwrap();
    let (mut app, cam) = start_view(true, false);
    if mode == "approach" {
        app.world_mut().entity_mut(cam).insert(VoxelCameraFade);
    }
    let (mut app, cam, front, back) = arrange_pair("soldier_snowman", (app, cam));
    let handle = prepare_pair(&mut app, cam, front, back);
    let models = app.world().resource::<Assets<VoxelModelAsset>>();
    let (centre, _) = bind_axis(models.get(&handle).unwrap());
    let eye = |z| Transform::from_translation(centre + Vec3::Z * z);
    let z = match sample {
        "inner" => 25.,
        "outer" | "pixels" => 33.,
        _ => panic!("unknown sample"),
    };
    app.world_mut()
        .entity_mut(cam)
        .insert(eye(if mode == "approach" { 45. } else { z }));
    for _ in 0..20 {
        app.update();
    }
    assert!(report(&app, cam).unwrap().complete);
    let base = allocated(&app);
    supervision::admit(&mut app, "entry").unwrap();
    let mut camera = app.world_mut().entity_mut(cam);
    camera.insert(eye(z));
    match mode {
        "fixed" => {
            camera.insert((VoxelCameraFade, VoxelCameraFadeRange::default()));
        }
        "toggle" => {
            camera.insert(VoxelCameraFade);
        }
        "off" | "approach" => {}
        _ => panic!("unknown entry mode"),
    }
    if sample == "pixels" {
        supervision::admit_timing(&mut app, "images").unwrap();
        supervision::boundary(&mut app, "before").unwrap();
        first_frames(&mut app, cam);
    } else {
        let clock = Instant::now();
        app.update();
        let first = clock.elapsed().as_secs_f64() * 1000.;
        let mut peak = allocated(&app);
        for _ in 0..30 {
            app.update();
            peak = peak.max(allocated(&app));
        }
        let mut prior = report(&app, cam).unwrap();
        let steady = allocated(&app);
        supervision::admit_timing(&mut app, "stationary").unwrap();
        supervision::boundary(&mut app, "before").unwrap();
        let mut times = [0.; 121];
        for ms in &mut times {
            let clock = Instant::now();
            app.update();
            *ms = clock.elapsed().as_secs_f64() * 1000.;
            let current = report(&app, cam).unwrap();
            assert!(current.complete && current.expected == 2);
            assert_eq!(current.frame, prior.frame + 1);
            prior = current;
        }
        let status = app.world().resource::<VoxelRenderStatus>();
        let partial = mode != "off" && (mode != "fixed" || z < 30.);
        match profile().as_str() {
            "ultra" => assert_eq!(status.raster(cam).unwrap().partial, usize::from(partial)),
            "high" => assert_eq!(status.view(cam).unwrap().has_indirect_fade(), partial),
            _ => {}
        }
        times.sort_by(f64::total_cmp);
        eprintln!(
            "reach,{case},{first:.4},{:.4},{:.4},{base},{peak},{steady}",
            times[60], times[114]
        );
    }
    supervision::boundary(&mut app, "after").unwrap();
}

fn first_frames(app: &mut App, cam: Entity) {
    let (tx, rx) = mpsc::channel();
    for i in 0..12 {
        capture(app.world_mut(), i, tx.clone());
        app.update();
        let status = app.world().resource::<VoxelRenderStatus>();
        eprintln!("entry,{i},{:?},{:?}", status.view(cam), status.raster(cam));
    }
    let mut frames = std::collections::BTreeMap::new();
    let start = Instant::now();
    while frames.len() < 12 {
        assert!(start.elapsed() < Duration::from_secs(20));
        app.update();
        frames.extend(rx.try_iter());
    }
    let out = PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    for (i, pixels) in &frames {
        assert_eq!(pixels.len(), SIZE.element_product() as usize * 4);
        let changed = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(frames[&11].as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        eprintln!("delta,{i},{changed}");
        if changed > 0 || *i == 11 {
            std::fs::write(out.join(format!("{i}.rgba")), pixels).unwrap();
        }
    }
    assert!(
        frames.values().all(|pixels| pixels == &frames[&11]),
        "unstable first fade"
    );
}
