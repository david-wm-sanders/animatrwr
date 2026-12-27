//! Compare the 6B full-precision sweep with RGBA8 baked into tile candidates.
//! Verification retains both sets of hit buffers. Exclude this from timings.
use super::*;
use bevy_rwr_assets::VoxelPosition;

const ROUNDING: f32 = 0.5 / 255. + 2e-6;

fn compare_samples(reference: &Surface, projected: &Surface, fx: Effect, points: u32) {
    assert!(check_samples(reference, projected, fx, points)[0] > 0);
}

// A close camera can miss an entire cloud during the capsule flight.
pub(super) fn check_samples(
    reference: &Surface,
    projected: &Surface,
    fx: Effect,
    points: u32,
) -> [usize; 2] {
    assert_eq!(reference.hits.len(), projected.hits.len());
    let mut layers = [0_usize; 2];
    for (i, ((a, b), (&before, &after))) in reference
        .pixels
        .iter()
        .zip(&projected.pixels)
        .zip(reference.hits.iter().zip(&projected.hits))
        .enumerate()
    {
        assert_eq!(
            (a.owner, a.depth.to_bits()),
            (b.owner, b.depth.to_bits()),
            "sample {i}"
        );
        assert_eq!(before.depth.to_bits(), after.depth.to_bits());
        assert_eq!(before.rgba & 0x00ff_ffff, after.rgba & 0x00ff_ffff);
        assert_eq!(after.rgba, b.color);
        if a.owner == 0 {
            continue;
        }
        layers[((a.owner - 1) / points) as usize] += 1;
        // Check raw layer alpha even if the character-wide opacity is zero.
        let expected = shade(before, [1., fx[1], fx[2], 0.]);
        assert!(
            expected.abs_diff_eq(shade(after, SOLID), ROUNDING),
            "sample {i}"
        );
    }
    eprintln!(
        "layers,points={points},main={},outline={},sweep={}",
        layers[0],
        layers[1],
        fx[2] > 0.
    );
    layers
}

pub(super) fn compare_image(name: &str, reference: &[Vec4], projected: &[Vec4], swept: bool) {
    compare_sweeps(name, reference, projected, u8::from(swept));
}

pub(super) fn compare_sweeps(name: &str, reference: &[Vec4], projected: &[Vec4], swept: u8) {
    let mut max_linear = 0_f32;
    let mut changed = 0;
    let mut alpha_changes = 0;
    let mut max_alpha = 0;
    assert_eq!(reference.len(), projected.len());
    for (&a, &b) in reference.iter().zip(projected) {
        max_linear = max_linear.max((a - b).abs().max_element());
        let (a, b) = (rgba(a), rgba(b));
        changed += usize::from(a != b);
        alpha_changes += usize::from(a[3] != b[3]);
        max_alpha = max_alpha.max(a[3].abs_diff(b[3]));
    }
    eprintln!(
        "projection,{name},linear={max_linear},rgba={changed},alpha={alpha_changes},max_alpha={max_alpha}"
    );
    // Each independently swept surface can contribute at most half a
    // linear byte before unpremultiplication. Unswept views must be exact.
    assert!(max_linear <= ROUNDING * f32::from(swept) && max_alpha <= swept);
}

fn scene(
    trial: &mut Trial,
    name: &str,
    cam: &Camera,
    path: Pathway,
    actors: &[(&VoxelModelAsset, Instance)],
    fx: [Effect; 2],
) -> Vec<Vec4> {
    let mut clouds = Vec::new();
    let mut remaining = [OFF; 2];
    assert!((1..=2).contains(&actors.len()));
    for (i, (model, draw)) in actors.iter().enumerate() {
        let frame = cam.frame(&mut trial.renderer, &model.points, draw, true);
        assert!(frame.centres.is_none() && frame.skin_jobs == 0);
        let reference = trial.surface(&frame, path);
        let (projected, uniform) = trial.projected_surface(&frame, path, fx[i]);
        compare_samples(&reference, &projected, fx[i], frame.batches[0].count);
        clouds.push((reference, projected));
        remaining[i] = uniform;
    }
    let last = clouds.last().unwrap();
    let before = trial.resolve(&clouds[0].0, &last.0, fx);
    let after = trial.resolve(&clouds[0].1, &last.1, remaining);
    compare_image(name, &before, &after, fx[0][2] > 0.);
    after
}

// The red front point fades completely while the lower blue point behind
// it stays opaque. Only a separate green cloud may show through.
fn hidden_front(trial: &mut Trial) {
    let cam = Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * 12.);
    let voxel = |z, color, bone_index| VoxelPoint {
        position: VoxelPosition::new(0, 0, z).unwrap(),
        color,
        bone_index,
    };
    let points = [
        voxel(0, LinearRgba::new(1., 0., 0., 0.6), 0),
        voxel(-4, LinearRgba::BLUE, 1),
    ];
    let mut draw = Instance::new(0..2);
    draw.pose[0] = Mat4::from_translation(Vec3::Y * 0.2);
    draw.pose[1] = Mat4::from_translation(Vec3::NEG_Y * 0.2);
    let frame = cam.frame(&mut trial.renderer, &points, &draw, true);
    // Half a sweep must multiply the source alpha (153/255). A layer
    // using the outline colour instead starts from its own opaque alpha.
    let centre = 64 * 128 + 64;
    let mid = [1., 0.7, 1., 0.];
    let (partial, _) = trial.projected_surface(&frame, Pathway::Regions, mid);
    let reference = trial.surface(&frame, Pathway::Regions);
    compare_samples(&reference, &partial, mid, 2);
    assert!(matches!(partial.pixels[centre * 4].color >> 24, 76 | 77));
    assert!(
        partial
            .pixels
            .iter()
            .any(|p| p.owner == 3 && matches!(p.color >> 24, 127 | 128))
    );

    let fx = [1., 0., 0.1, 0.];
    let (front, uniform) = trial.projected_surface(&frame, Pathway::Regions, fx);
    compare_samples(&reference, &front, fx, 2);
    for p in &front.pixels[centre * 4..centre * 4 + 4] {
        assert_eq!(p.owner, 1);
        assert_eq!(p.color >> 24, 0);
    }
    let frame = cam.frame(
        &mut trial.renderer,
        &[voxel(-8, LinearRgba::new(0., 1., 0., 1.), 0)],
        &Instance::new(0..1),
        true,
    );
    let (back, _) = trial.projected_surface(&frame, Pathway::Flat, SOLID);
    let image = trial.resolve(&front, &back, [uniform, SOLID]);
    assert_eq!(image[centre], Vec4::new(0., 1., 0., 1.));
}

pub(super) fn review(
    app: &mut App,
    trial: &mut Trial,
    [agent, panda, cowboy]: [&VoxelModelAsset; 3],
    clip: &AnimationClip,
) {
    let cam = Camera::new(UVec2::splat(320), TARGET, Vec3::new(14., 9., 88.));
    // Reuse the same two projection pipelines through effect toggles.
    for (tick, active) in [(75_u16, true), (76, false), (77, true)] {
        app.update();
        let time = f32::from(tick) / 30.;
        let draw = pose(
            cowboy,
            clip,
            (time * clip.speed).rem_euclid(clip.end_time),
            Vec3::ZERO,
        );
        let name = format!("motion-{tick}");
        let effect = if active { motion::sweep(time) } else { SOLID };
        let image = scene(
            trial,
            &name,
            &cam,
            Pathway::Flat,
            &[(cowboy, draw)],
            [effect, OFF],
        );
        if tick == 75 {
            write(&mut output(&name), &image);
        }
        if std::env::var_os("RWR_RASTER_PILOT").is_some() {
            return;
        }
    }
    app.update();
    hidden_front(trial);
    stills(agent, panda, clip, |name, camera, actors, path| {
        app.update();
        let second = if actors.len() == 2 { SOLID } else { OFF };
        let image = scene(trial, name, camera, path, actors, [SOLID, second]);
        write(&mut output(&format!("{name}-classic-compute")), &image);
        if name == "close" || actors.len() == 2 {
            app.update();
            let mut fx = motion::sweep(2.5);
            // Exercise camera-wide opacity alongside the baked height factor.
            fx[0] = 0.625;
            scene(
                trial,
                &format!("{name}-mixed"),
                camera,
                path,
                actors,
                [fx, second],
            );
        }
    });
}
