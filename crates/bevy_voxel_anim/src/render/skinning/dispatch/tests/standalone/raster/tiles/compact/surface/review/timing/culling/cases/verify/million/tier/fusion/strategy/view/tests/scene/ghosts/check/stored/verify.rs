//! Compare against dense, per-instance Stage 8 captures. Never consult
//! the sparse directory when deriving the expected pixel or draw order.
use super::*;

#[test]
fn validate_stored_shaders() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let mixed = ResolveShader::mixed_source(&Stored::shader(), 128, Stored::CPU_REPLAY);
    for source in [mixed, standalone_source()] {
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    }
}

pub(super) fn fixture(app: &mut App) -> Entity {
    arms(app, false)
}

pub(super) fn arms(app: &mut App, transparent: bool) -> Entity {
    let (models, clip) = arm_models(transparent);
    fixture_models(app, models, &clip)
}

pub(super) fn arm_models(
    transparent: bool,
) -> (impl Iterator<Item = VoxelModelAsset>, AnimationClip) {
    let mut assets = Assets::<VoxelModelAsset>::default();
    let handles = [LinearRgba::RED, LinearRgba::BLUE].map(|colour| {
        let mut model = crate::plugin_tests::arm();
        for point in &mut model.points {
            point.color = colour;
            if transparent && point.position.as_ivec3().z == 1 {
                point.color.alpha = 0.;
            }
        }
        assets.add(model)
    });
    let clip = crate::plugin_tests::clips()
        .clips
        .into_iter()
        .next()
        .unwrap();
    let models =
        (0..9).map(move |rank| assets.get(&handles[rank % handles.len()]).unwrap().clone());
    (models, clip)
}

pub(super) fn fixture_models(
    app: &mut App,
    models: impl Iterator<Item = VoxelModelAsset>,
    clip: &AnimationClip,
) -> Entity {
    sized_models(app, models, clip, EXTENT)
}

pub(super) fn sized_models(
    app: &mut App,
    models: impl Iterator<Item = VoxelModelAsset>,
    clip: &AnimationClip,
    size: UVec2,
) -> Entity {
    let cam = camera_at_size(app, size);
    let id = render_id(app, cam);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let host = world.resource::<Host>();
    let view = world.get::<ExtractedView>(id).unwrap();
    let device = world.resource::<RenderDevice>();
    let tiers: Vec<_> = models
        .map(|model| {
            State::model_tier(
                key_for_size(size),
                review_for_size(view, size),
                model,
                clip.clone(),
            )
        })
        .collect();
    let provider = ProviderView::new::<Stored>(device).unwrap();
    let limits = device.limits();
    let account = world.resource::<budget::Account>();
    let grant = budget::Grant::new(
        &account.shared,
        &limits,
        size,
        tiers.iter().map(|tier| tier.planned_capacity(&limits).1),
    )
    .expect("stored fixture exceeds the device budget");
    let clouds = tiers
        .into_iter()
        .map(|tier| State::from_tier(host, key_for_size(size), tier))
        .collect();
    let stored = Stored {
        size,
        grant,
        clouds,
        positions: vec![],
        reverse_bins: false,
        pages: None,
        pending: default(),
        standalone: surface_pipeline(device, standalone_source().into()),
        mixed: default(),
    };
    world
        .entity_mut(id)
        .insert((stored, provider, TileBatching::default()));
    // Keep the Plan 25 mesh pool fixed across 128-tile batches.
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: budget::POOL,
    });
    cam
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Glass {
    Absent,
    Full,
    Half,
}

pub(super) fn full_glass(app: &App, cam: Entity, image: &[u8]) -> usize {
    compare_stored(app, cam, image, Glass::Full)
}

fn compare_stored(app: &App, cam: Entity, image: &[u8], glass: Glass) -> usize {
    let world = app.sub_app(RenderApp).world();
    let id = render_id(app, cam);
    let stored = world.get::<Stored>(id).unwrap();
    assert_eq!(stored.mixed.load(Ordering::Relaxed), glass != Glass::Absent);
    let gpu = &world.resource::<Host>().pipes.renderer.gpu;
    let n = stored.positions.len();
    let pages: Vec<_> = stored
        .clouds
        .iter()
        .take(n)
        .map(|s| words::<Pair>(gpu, &s.runner.stream.saved))
        .collect();
    let z = app.world().get::<Transform>(cam).unwrap().translation.z;
    let clip = app.world().get::<BevyCamera>(cam).unwrap().clip_from_view();
    let plane = clip.project_point3(Vec3::NEG_Z * z.abs()).z;
    let mut stack = Vec::with_capacity(n + 1);
    let mut deepest = 0;
    let mut ink_only = 0;
    // Bit 0 for Standard ink, bit 1 for body. A value of 1 means
    // dropping this entire composition tile would lose only contours.
    let mut coverage = [0_u8; 256];
    let mut max_error = 0;
    let mut empty = 0;
    for pixel in 0..image.len() / 4 {
        let mut sum = Vec3::ZERO;
        let tile = &mut coverage[(pixel / 256 / 16) * 16 + pixel % 256 / 16];
        for lane in 0..4 {
            stack.clear();
            let slot = address(pixel, lane);
            for page in &pages {
                let [depth, rgba] = page[slot];
                if rgba != 0 {
                    let colour =
                        Vec4::from_array(rgba.to_le_bytes().map(f32::from)).truncate() / 255.;
                    *tile |= if colour == Vec3::ZERO { 1 } else { 2 };
                    stack.push((depth, colour));
                }
            }
            if stack.is_empty() {
                empty += 1;
            } else if stack.iter().all(|(_, c)| *c == Vec3::ZERO) {
                ink_only += 1;
            }
            if glass == Glass::Full || (glass == Glass::Half && (pixel % 256 < 128) == (z > 0.)) {
                stack.push((plane.to_bits(), Vec3::ZERO));
            }
            deepest = deepest.max(stack.len());
            // Stable reverse-Z ordering preserves rank at ties, even when
            // the GPU saw contributors in reverse insertion order.
            stack.sort_by_key(|(d, _)| *d);
            sum += stack.iter().fold(Vec3::Y, |rgb, (_, c)| rgb.midpoint(*c));
        }
        max_error = max_error.max(check_pixel(image, pixel, sum * 0.25));
    }
    assert!(empty > 0);
    if n > 0 {
        assert!(ink_only > 0);
    }
    if n > 0 && stored.positions.windows(2).all(|pair| pair[0] == pair[1]) {
        assert_eq!(deepest, n + usize::from(glass != Glass::Absent));
    }
    let refs = stored.pages.as_ref().unwrap().active;
    let batches = world.get::<TileBatching>(id).unwrap().counts();
    if glass != Glass::Absent {
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
            Some(Ok(()))
        );
        if glass == Glass::Full {
            assert_eq!(batches, (256, 2));
        } else {
            assert!(
                (129..256).contains(&batches.0),
                "expected a partial final batch: {batches:?}"
            );
            assert_eq!(batches.1, 2);
            eprintln!("partial_batch,{},{}", batches.0, batches.1);
        }
    }
    eprintln!(
        "stored,{n},{z},{glass:?},{refs},{deepest},{ink_only},{empty},{max_error},{}",
        blake3::hash(image)
    );
    let mut histogram = [0_usize; 4];
    for mask in coverage {
        histogram[usize::from(mask)] += 1;
    }
    // Empty, outline-only, body-only, both.
    assert!(256 - histogram[0] <= refs);
    eprintln!("ink_tiles,{}", histogram[1]);
    histogram[1]
}

fn check(app: &mut App, cam: Entity, positions: &[Vec3], z: f32, glass: Glass) -> (Vec<u8>, usize) {
    app.world_mut().entity_mut(cam).insert(eye(z));
    let id = render_id(app, cam);
    let mut reference = Vec::new();
    let mut ink_tiles = 0;
    for reverse in [false, true] {
        {
            let world = app.sub_app_mut(RenderApp).world_mut();
            let mut stored = world.get_mut::<Stored>(id).unwrap();
            stored.positions = positions.to_vec();
            stored.reverse_bins = reverse;
        }
        app.update();
        let image = screenshot(app, cam);
        demand::compare(app, cam, &image, glass != Glass::Absent);
        if reverse {
            assert!(reference == image, "instance insertion changed the frame");
        } else {
            ink_tiles = compare_stored(app, cam, &image, glass);
            reference = image;
        }
    }
    (reference, ink_tiles)
}

#[test]
#[ignore = "Supervised sparse cloud directory and independent Standard surfaces"]
fn verify_bevy_stored() {
    configured_case(setup_stored, exercise);
}

pub(super) fn exercise(app: &mut App) {
    let cam = fixture(app);
    let pair = [Vec3::Z * 2., Vec3::NEG_Z * 2.];
    let tied = [Vec3::ZERO; 9];
    let mut split = [Vec3::NEG_X * 4., Vec3::X * 4., Vec3::X * 4.];
    check(app, cam, &[], 12., Glass::Absent);
    check(app, cam, &[Vec3::ZERO], 12., Glass::Absent);
    for z in [12., -12.] {
        let (image, _) = check(app, cam, &pair, z, Glass::Absent);
        let rgb = if z > 0. {
            Vec3::new(0.5, 0.25, 0.25)
        } else {
            Vec3::new(0.25, 0.25, 0.5)
        };
        check_pixel(&image, 128 * 256 + 128, rgb);
    }
    let (before, _) = check(app, cam, &split, 12., Glass::Absent);
    split[2] = Vec3::NEG_X * 3.;
    let (after, _) = check(app, cam, &split, 12., Glass::Absent);
    assert!(before != after);
    // Walk the silhouette across a whole tile in roughly 2 px steps.
    // At least one frame must exercise a tile with ink but no body.
    let mut ink_tiles = 0;
    for step in 1..=8_u8 {
        let shift = Vec3::X * (f32::from(step) / 14.);
        ink_tiles += check(app, cam, &[shift], 12., Glass::Absent).1;
    }
    assert!(ink_tiles > 0, "no outline-only tiles exercised");
    check(app, cam, &tied[..3], 12., Glass::Absent);
    check(app, cam, &tied, 12., Glass::Absent);
    let glass = pane(app, Transform::IDENTITY, AlphaMode::Blend);
    update_until(app, |a| {
        a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
    });
    for z in [12., -12.] {
        check(app, cam, &tied, z, Glass::Full);
        check(app, cam, &pair, z, Glass::Full);
    }
    check(app, cam, &[], 12., Glass::Full);
    app.world_mut()
        .entity_mut(glass)
        .insert(Transform::from_xyz(-50., 1., 0.));
    for z in [12., -12.] {
        check(app, cam, &pair, z, Glass::Half);
    }
    app.world_mut().despawn(glass);
    check(app, cam, &[], 12., Glass::Absent);
}

// Validate the footprint independently of the CPU bin bounds. Only the
// final tile can receive a second mesh fragment at the same sample.
fn check_last_tile(clean: &[u8], crowded: &[u8]) -> usize {
    assert_eq!(clean.len(), 256 * 256 * 4);
    assert_eq!(crowded.len(), clean.len());
    let clean = clean.as_chunks::<4>().0;
    let crowded = crowded.as_chunks::<4>().0;
    let mut changed = 0;
    for (i, (a, b)) in clean.iter().zip(crowded).enumerate() {
        if a != b {
            assert!(i % 256 >= 240 && i / 256 >= 240);
            changed += 1;
        }
    }
    assert!(changed > 0);
    changed
}

fn output_count(app: &App) -> usize {
    bevy_msaa_oit::experimental::retained_outputs(app.sub_app(RenderApp).world()).count()
}

#[test]
#[ignore = "Supervised two-view admission and final-tile mesh overflow"]
fn verify_bevy_stored_budget() {
    configured_case(setup_stored, |app| {
        let pool = app
            .sub_app(RenderApp)
            .world()
            .resource::<budget::Account>()
            .shared
            .clone();
        let base = pool.current();
        assert_eq!(base, (0, Capacity::SHARED_BYTES));
        let first = fixture(app);
        pane(app, Transform::IDENTITY, AlphaMode::Blend);
        update_until(app, |a| {
            a.world().resource::<MsaaOitDiagnostics>().rendered(first) == Some(Ok(()))
        });
        let (clean, _) = check(app, first, &[Vec3::ZERO; 9], 12., Glass::Full);
        let one = pool.current();
        let second = fixture(app);
        let (control, _) = check(app, second, &[Vec3::ZERO; 9], 12., Glass::Full);
        assert!(clean == control);
        let two = pool.current();
        assert_eq!(two, (one.0 * 2, one.1 * 2 - base.1));
        assert_eq!(output_count(app), 2);
        let output = |app: &App| {
            bevy_msaa_oit::experimental::retained_outputs(app.sub_app(RenderApp).world())
                .find(|(view, _)| view.main_entity.id() == first)
                .unwrap()
                .1
        };
        let original = output(app);
        eprintln!("accounts,{base:?},{one:?},{two:?}");

        // The full pane uses every primary node. A small second pane
        // reaches only tile (15, 15), last in CPU row-major order.
        let patch = pane(
            app,
            Transform::from_xyz(4.27, -3.27, 1.).with_scale(Vec3::splat(0.002)),
            AlphaMode::Blend,
        );
        app.update();
        let crowded = screenshot(app, second);
        let changed = check_last_tile(&clean, &crowded);
        app.world_mut().entity_mut(first).insert(MsaaOit {
            fragment_pool_bytes: MsaaOit::MIN_FRAGMENT_POOL_BYTES,
        });
        let rejected = screenshot(app, first);
        let world = app.sub_app(RenderApp).world();
        assert_eq!(
            world
                .get::<TileBatching>(render_id(app, first))
                .unwrap()
                .counts(),
            (256, 256)
        );
        let diagnostics = app.world().resource::<MsaaOitDiagnostics>();
        assert_eq!(
            diagnostics.rendered(first),
            Some(Err(bevy_msaa_oit::MsaaOitError::Overflow))
        );
        assert_eq!(diagnostics.rendered(second), Some(Ok(())));
        assert_eq!(output(app), original);
        assert_eq!(rejected.len(), clean.len());
        assert!(
            rejected
                .as_chunks::<4>()
                .0
                .iter()
                .all(|rgba| *rgba == [0, 255, 0, 255])
        );
        assert!(screenshot(app, second) == crowded);
        // Capture the first frame after removing the excess fragments.
        // Keep the tiny pool, all nine clouds and the same output buffer.
        app.world_mut().despawn(patch);
        assert!(screenshot(app, first) == clean);
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(first),
            Some(Ok(()))
        );
        assert_eq!(output(app), original);
        assert_eq!(pool.current(), two);
        app.world_mut().despawn(second);
        app.update();
        assert_eq!(pool.current(), one);
        assert_eq!(output_count(app), 1);
        app.world_mut().despawn(first);
        app.update();
        assert_eq!(output_count(app), 0);
        assert_eq!(pool.current(), base);
        eprintln!(
            "final_tile,{changed},{:?},{},{}",
            pool.trial_peak(),
            blake3::hash(&clean),
            blake3::hash(&crowded)
        );
    });
}
