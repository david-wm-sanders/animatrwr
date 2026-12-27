//! Height sweeps and near-camera checks on the winning surface.
use super::*;
use bevy_rwr_assets::VoxelPosition;
pub(super) fn sweep(t: f32) -> Effect {
    // Five seconds each way, with 250 ms acceleration and braking.
    let ramp = t.min(5. - t);
    let d = if ramp < 0.25 {
        2. * ramp * ramp
    } else {
        ramp - 0.125
    };
    let u = if t <= 2.5 { d / 4.75 } else { 1. - d / 4.75 };
    [1., 232. * u - 6., 165., 0.]
}

#[test]
fn height_and_distance_are_independent() {
    let hit = Hit {
        depth: 0.01,
        rgba: u32::MAX,
        height: 27.5,
        distance: 5.,
    };
    assert_eq!(shade(hit, sweep(0.)), Vec4::ZERO);
    assert_eq!(shade(hit, sweep(2.5)), Vec4::splat(0.5));
    assert_eq!(shade(hit, sweep(5.)), Vec4::ONE);
    assert_eq!(shade(hit, NEAR), Vec4::splat(0.5));
}

// Record compact evidence for every frame. In particular, compare against
// hardware on the same adapter before interpreting cross-API differences.
fn check_motion(
    hardware: &Hardware,
    trial: &Trial,
    frame: &Frame,
    s: &Surface,
    tick: u16,
    points: &[VoxelPoint],
    fx: Effect,
) {
    let raw = hardware.samples(&trial.renderer.gpu, frame);
    let mut different = 0;
    let mut coverage = 0;
    let mut ulp = 0;
    let native: Vec<_> = raw.iter().map(|r| r[0]).collect();
    let computed: Vec<_> = s.pixels.iter().map(|p| p.owner).collect();
    for (p, [id, depth]) in s.pixels.iter().zip(&raw) {
        if p.owner == *id {
            ulp = ulp.max(p.depth.to_bits().abs_diff(*depth));
        } else {
            different += 1;
            coverage += usize::from((p.owner == 0) != (*id == 0));
        }
    }
    let fingerprint = |ids: &[u32]| blake3::hash(bytemuck::cast_slice(ids));
    eprintln!(
        "sweep,{tick},{different},{coverage},{ulp},{},{}",
        fingerprint(&native),
        fingerprint(&computed)
    );
    // Measure whether a changed owner changes the visible result. Look
    // up both colours and heights independently of the resolve shader.
    if different > 0 {
        let centres: Vec<Vec4> = read(&trial.renderer.gpu, frame.staged_centres());
        let pixel = |ids: &[u32]| {
            let mut sum = Vec4::ZERO;
            for &id in ids {
                if id == 0 {
                    continue;
                }
                let index = (id as usize - 1) % points.len();
                let rgba = if id as usize > points.len() {
                    0xff00_0000
                } else {
                    crate::point_buffer::pack_color(points[index].color.to_f32_array())
                };
                sum += shade(
                    Hit {
                        depth: 0.,
                        rgba,
                        height: centres[index].y,
                        distance: 0.,
                    },
                    fx,
                );
            }
            rgba(sum * 0.25)
        };
        let changed = native
            .as_chunks::<4>()
            .0
            .iter()
            .zip(computed.as_chunks::<4>().0)
            .filter(|(a, b)| a != b && pixel(&a[..]) != pixel(&b[..]))
            .count();
        eprintln!("sweep_pixels,{tick},{changed}");
    }
    if matches!(tick, 91 | 226) {
        // Four pixels where the two APIs differed in the first moving run.
        let row = 4 * (105 * 320 + 166);
        eprintln!(
            "edge,{tick},{:?},{:?}",
            &native[row..row + 16],
            &computed[row..row + 16]
        );
    }
}

pub(super) fn motion(
    app: &mut App,
    trial: &mut Trial,
    model: &VoxelModelAsset,
    clip: &AnimationClip,
) {
    let cam = Camera::new(UVec2::splat(320), TARGET, Vec3::new(14., 9., 88.));
    let hardware = Hardware::new(&trial.renderer, cam.size);
    let mut file = output("sweep");
    for tick in 0_u16..324 {
        app.update();
        let time = f32::from(tick) / 30.;
        let draw = pose(
            model,
            clip,
            (time * clip.speed).rem_euclid(clip.end_time),
            Vec3::ZERO,
        );
        let frame = cam.frame(&mut trial.renderer, &model.points, &draw, true);
        let s = trial.surface(&frame, Pathway::Flat);
        let progress = f32::from(tick.min(150).min(324 - tick)) / 30.;
        let fx = sweep(progress);
        check_motion(&hardware, trial, &frame, &s, tick, &model.points, fx);
        let image = trial.resolve(&s, &s, [fx, OFF]);
        if [0, 75, 150, 174, 249, 323].contains(&tick) {
            let fused = trial.surface(&frame, Pathway::Fused);
            assert!(
                s.hits.iter().eq(&fused.hits),
                "fused centre mismatch at frame {tick}"
            );
            assert!(image.iter().eq(&trial.resolve(&fused, &fused, [fx, OFF])));
            if tick == 0 {
                assert!(image.iter().all(|p| *p == Vec4::ZERO));
            }
            if tick == 150 {
                assert!(image.iter().eq(&trial.resolve(&s, &s, [SOLID, OFF])));
            }
            if tick == 75 {
                assert!(
                    s.hits
                        .iter()
                        .zip(&s.pixels)
                        .any(|(&h, p)| p.owner > frame.batches[0].count
                            && (0.1..0.9).contains(&shade(h, fx).w))
                );
            }
            write(&mut output(&format!("motion-{tick}")), &image);
        }
        write(&mut file, &image);
    }
}

pub(super) fn near(trial: &mut Trial) {
    // The blue point is nine units behind red, always outside the fade.
    // Even a completely faded red winner must hide blue within this cloud.
    let points = [(0, LinearRgba::RED), (-9, LinearRgba::BLUE)].map(|(z, color)| VoxelPoint {
        position: VoxelPosition::new(0, 0, z).unwrap(),
        color,
        bone_index: 0,
    });
    for (z, alpha) in [(2., 0.), (5., 0.5), (8., 1.)] {
        let cam = Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * z);
        for count in 1..=2 {
            let frame = cam.frame(&mut trial.renderer, &points, &Instance::new(0..count), true);
            let s = trial.surface(&frame, Pathway::Regions);
            let fused = trial.surface(&frame, Pathway::Fused);
            assert!(s.hits.iter().eq(&fused.hits));
            let image = trial.resolve(&s, &s, [NEAR, OFF]);
            assert!(image.iter().eq(&trial.resolve(&fused, &fused, [NEAR, OFF])));
            assert_eq!(image[64 * 128 + 64], Vec4::new(alpha, 0., 0., alpha));
            assert!(
                s.pixels
                    .iter()
                    .any(|p| p.owner == frame.batches[0].count + 1)
            );
            for (h, p) in s.hits.iter().zip(&s.pixels).filter(|(_, p)| p.owner != 0) {
                assert_eq!(h.distance, z);
                if p.owner > 1 {
                    assert!((0.1 / h.depth - z - 2.5).abs() < 1e-4);
                }
            }
            assert!(image.iter().all(|v| v.z == 0. && v.w <= alpha));
        }
    }
}

// Fly through a running foreground model. A second independently
// rasterised character must remain visible behind its faded surface.
pub(super) fn approach(
    app: &mut App,
    trial: &mut Trial,
    model: &VoxelModelAsset,
    rear: &VoxelModelAsset,
    clip: &AnimationClip,
) {
    let mut file = output("approach");
    let mut previous_clear = false;
    let mut fading = 0;
    let mut clear = 0;
    for tick in 0_u16..90 {
        app.update();
        let t = f32::from(tick);
        let cam = Camera::new(
            UVec2::splat(192),
            TARGET - Vec3::Z * 65.,
            Vec3::Z * (85. - 0.45 * t),
        );
        let time = (t / 30. * clip.speed).rem_euclid(clip.end_time);
        let front = pose(model, clip, time, Vec3::ZERO);
        let frame = cam.frame(&mut trial.renderer, &model.points, &front, true);
        let a = trial.surface(&frame, Pathway::Regions);
        let back = pose(rear, clip, time, -Vec3::Z * 65.);
        let rear_frame = cam.frame(&mut trial.renderer, &rear.points, &back, true);
        let b = trial.surface(&rear_frame, Pathway::Flat);
        let image = trial.resolve(&a, &b, [NEAR, SOLID]);
        let visible = a.hits.iter().filter(|h| h.distance > 2.).count();
        if visible == 0 || previous_clear {
            eprintln!("flight,{tick},{visible}");
        }
        previous_clear = visible == 0;
        for (x, y) in a.hits.iter().zip(&b.hits) {
            if x.depth > y.depth && y.depth > 0. {
                if x.distance <= 2. {
                    clear += 1;
                } else if x.distance < 8. {
                    fading += 1;
                }
            }
        }
        if tick % 5 == 0 {
            let fused = trial.surface(&frame, Pathway::Fused);
            assert!(
                a.hits.iter().eq(&fused.hits),
                "near centres differ at {tick}"
            );
            let other = trial.resolve(&fused, &b, [NEAR, SOLID]);
            assert!(image.iter().eq(&other), "near alpha differs at {tick}");
        }
        write(&mut file, &image);
    }
    assert!(clear > 0 && fading > 0);
    eprintln!("approach,clear={clear},partial={fading}");
}
