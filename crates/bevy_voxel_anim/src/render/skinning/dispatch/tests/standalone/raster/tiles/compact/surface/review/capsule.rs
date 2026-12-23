//! Match the Stage 5 camera and poses. Keep the per-point control unchanged.
use super::*;
use crate::proximity::CameraCapsule;

#[test]
#[ignore = "supervised 4x capsule flight with vanilla installation"]
fn profile_capsule_flight() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let models =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let xml = |name| std::fs::read_to_string(models.join(format!("{name}.xml"))).unwrap();
    let [cowboy, panda] =
        ["soldier_cowboy_pink", "costume_panda"].map(|name| parse_voxel_model(&xml(name)).unwrap());
    let animations = parse_animation_asset(&xml("soldier_animations")).unwrap();
    let clip = &animations.clips[animations.name_to_index["running"]];
    let renderer = Rasteriser::with_coverage(Coverage::Billboards {
        samples: 4,
        right: Vec3::X,
        up: Vec3::Y,
    });
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let mut trial = Trial::new(renderer);
    let mut file = output("capsule");
    let front = CameraCapsule::from_model(&cowboy);
    let rear = CameraCapsule::from_model(&panda);
    let offset = -Vec3::Z * 65.;
    eprintln!("front={front:?},rear={rear:?}");
    let mut hidden = 0;
    supervision::admit_timing(&mut app, "capsule-flight").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for tick in 0_u16..90 {
        app.update();
        let frame_time = f32::from(tick);
        let cam = Camera::new(
            UVec2::splat(192),
            TARGET + offset,
            Vec3::Z * (85. - 0.45 * frame_time),
        );
        let time = (frame_time / 30. * clip.speed).rem_euclid(clip.end_time);
        let eye = cam.view.translation;
        let distance = front.distance(&GlobalTransform::IDENTITY, eye);
        let rear_distance = rear.distance(&GlobalTransform::from_translation(offset), eye);
        let alpha = CameraCapsule::opacity(distance);
        let other = CameraCapsule::opacity(rear_distance);
        eprintln!("capsule,{tick},{distance},{alpha},{rear_distance},{other}");
        assert_eq!(other, 1.);
        let back = pose(&panda, clip, time, offset);
        let rear_frame = cam.frame(&mut trial.renderer, &panda.points, &back, true);
        let background_surface = trial.surface(&rear_frame, Pathway::Flat);
        let fx = [[alpha, 0., 0., 0.], SOLID];
        // Keep an independent draw in the oracle, even on frames that
        // can omit the foreground entirely in the live renderer.
        let draw = pose(&cowboy, clip, time, Vec3::ZERO);
        let frame = cam.frame(&mut trial.renderer, &cowboy.points, &draw, true);
        let foreground = trial.surface(&frame, Pathway::Regions);
        let image = trial.resolve(&foreground, &background_surface, fx);
        if (44..=51).contains(&tick) {
            assert_eq!(alpha, 0.);
        }
        if distance <= CameraCapsule::HIDDEN {
            hidden += 1;
            let background = trial.resolve(&background_surface, &background_surface, [SOLID, OFF]);
            assert!(image.iter().eq(&background));
        } else if distance >= CameraCapsule::OPAQUE {
            assert!(image.iter().eq(&trial.resolve(
                &foreground,
                &background_surface,
                [SOLID, SOLID]
            )));
        }
        let fused = trial.surface(&frame, Pathway::Fused);
        assert!(
            image
                .iter()
                .eq(&trial.resolve(&fused, &background_surface, fx))
        );
        write(&mut file, &image);
    }
    assert!(hidden > 0);
    eprintln!("hidden,{hidden}");
    midpoint(&mut trial, &cowboy, clip);
    supervision::boundary(&mut app, "after").unwrap();
}

fn midpoint(trial: &mut Trial, cowboy: &VoxelModelAsset, clip: &AnimationClip) {
    // A full-body shot makes the half-opacity test sensitive to both
    // filled and outline-only samples, even on the boots and hat.
    let cam = Camera::new(UVec2::splat(192), TARGET, Vec3::Z * 88.);
    let frame = cam.frame(
        &mut trial.renderer,
        &cowboy.points,
        &pose(cowboy, clip, 0.1, Vec3::ZERO),
        true,
    );
    let foreground = trial.surface(&frame, Pathway::Flat);
    let fused = trial.surface(&frame, Pathway::Fused);
    assert!(
        foreground
            .pixels
            .iter()
            .any(|p| p.owner > frame.batches[0].count)
    );
    let half = CameraCapsule::opacity(CameraCapsule::MIDPOINT);
    for effect in [SOLID, HALF, [1., 110., 165., 0.]] {
        let mut combined = effect;
        combined[0] *= half;
        let before = trial.resolve(&foreground, &foreground, [effect, OFF]);
        let after = trial.resolve(&foreground, &foreground, [combined, OFF]);
        assert!(before.iter().zip(&after).all(|(x, y)| *x * 0.5 == *y));
        assert!(
            after
                .iter()
                .eq(&trial.resolve(&fused, &fused, [combined, OFF]))
        );
    }
}
