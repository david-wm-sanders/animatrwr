//! Guarded, synchronous camera checks. Retire the buffers only after the
//! final screenshot and GPU readback have completed.
use super::*;

fn enable(app: &mut App, alpha: f32) {
    let render = app.sub_app_mut(RenderApp);
    assert!(!render.world().contains_resource::<Live>());
    let world = render.world();
    let size = world
        .get::<ExtractedView>(world.resource::<Route>().view)
        .unwrap()
        .viewport
        .zw();
    let live = Live::new(world, alpha, size);
    render.insert_resource(live);
}

fn disable(app: &mut App) {
    let completed = driver::completed(app);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let live = world.remove_resource::<Live>().unwrap();
    assert_eq!(live.recorded.load(Ordering::Relaxed), completed);
    live.retire();
}

fn overlay(app: &App, rejected: bool) -> Vec<Vec4> {
    let world = app.sub_app(RenderApp).world();
    let live = world.resource::<Live>();
    assert_eq!(
        live.recorded.load(Ordering::Relaxed),
        driver::completed(app)
    );
    let batch = &live.batch;
    let words = read::<u32>(world, &batch.heads, batch.heads.size());
    assert_eq!(*words.last().unwrap(), u32::from(rejected));
    let pixels = read::<[u16; 4]>(world, &batch.output, batch.output.size());
    assert!(
        pixels
            .iter()
            .all(|p| (p[3] == half::f16::NEG_ONE.to_bits()) == rejected)
    );
    pixels
        .into_iter()
        .map(|p| Vec4::from_array(p.map(|v| half::f16::from_bits(v).to_f32())))
        .collect()
}

pub(super) fn pixel(image: &[u8], width: u32, x: u32, y: u32) -> &[u8] {
    let start = (4 * (y * width + x)) as usize;
    &image[start..start + 4]
}

fn participant(app: &mut App, key: u32) -> Entity {
    let entity = sloping_wall(app, AlphaMode::Blend);
    app.world_mut()
        .entity_mut(entity)
        .insert((Participant(key), RenderLayers::layer(LAYER)));
    entity
}

fn arms() -> (App, Entity) {
    let (mut app, camera, actors) = correctness::coloured_arms();
    for (actor, z) in actors.into_iter().zip([2., -2.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .z = z;
    }
    install(&mut app);
    (app, camera)
}

fn material(app: &mut App, entity: Entity, edit: impl FnOnce(&mut StandardMaterial)) {
    let handle = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(entity)
        .unwrap()
        .0
        .clone();
    edit(
        &mut app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .get_mut(&handle)
            .unwrap(),
    );
}

#[test]
#[ignore = "Plan 37 4F, supervised linear 4x Bevy wall controls"]
fn intersecting_material() {
    let label = supervised_case();
    assert_eq!(label, "live-wall");
    let (mut app, camera) = arms();
    supervision::admit(&mut app, &label).unwrap();
    let glass = participant(&mut app, 0);
    for blend in [true, false] {
        // For the opaque control, keep the compositor running but suppress
        // the glass. The actual opaque wall writes Bevy's scene depth.
        if !blend {
            material(&mut app, glass, |m| m.base_color = Color::NONE);
            sloping_wall(&mut app, AlphaMode::Opaque);
        }
        for eye in [12., -12.] {
            let transform = Transform::from_xyz(0., 1., eye).looking_at(Vec3::Y, Vec3::Y);
            *app.world_mut().get_mut::<Transform>(camera).unwrap() = transform;
            app.update();
            let background = if blend { Vec3::Y } else { Vec3::ZERO };
            assert!(
                (0..30).any(|_| matches_colour(&screenshot(&mut app, camera)[..4], background))
            );
            let control = correctness::compare_half_opacity(&mut app, camera);
            enable(&mut app, 0.5);
            let image = screenshot(&mut app, camera);
            let lanes = overlay(&app, false);
            let clip = app.world().get::<Camera>(camera).unwrap().clip_from_view();
            for x in [102, 128, 154] {
                let wanted = reference::wall(&app, camera, &control, x, blend);
                let actual = pixel(&image, SIZE, x, SIZE / 2);
                eprintln!("live_wall,{blend},{eye},{x},{actual:?},{wanted:?}");
                assert!(matches_colour(actual, wanted));
                let p = UVec2::new(x, SIZE / 2);
                for (lane, offset) in (0..4).zip(SAMPLES) {
                    let mut hits = clouds(&control, p, lane);
                    let depth = reference::wall_depth(clip, transform, p.as_vec2() + offset);
                    if blend {
                        hits.push(Hit::new(Source::Mesh(0, 0), depth, Vec3::ZERO, 0.5));
                    }
                    let expected = composite(Vec4::ZERO, if blend { 0. } else { depth }, &mut hits);
                    assert_eq!(lanes[((SIZE / 2 * SIZE + x) * 4 + lane) as usize], expected);
                }
            }
            disable(&mut app);
        }
    }
    driver::summary(&mut app, &label).unwrap();
}

fn at(x: f32, z: f32) -> Transform {
    Transform::from_xyz(x, 1., z).with_scale(Vec3::splat(0.03))
}

fn check_motion(app: &mut App, cam: Entity, glass: Entity, reference: &Evidence) {
    let outlines = reference
        .winners
        .iter()
        .filter(|[depth, _, _, owner]| f32::from_bits(*depth) >= 0. && owner & 1 == 0)
        .count();
    assert!(outlines > 0);
    eprintln!("live_outlines,{outlines}");
    let clip = app.world().get::<Camera>(cam).unwrap().clip_from_view();
    for z in [6., 0., -6.] {
        *app.world_mut().get_mut::<Transform>(glass).unwrap() = at(0., z);
        let shot = screenshot(app, cam);
        let output = overlay(app, false);
        let depth = clip.project_point3(Vec3::Z * (z - 12.)).z;
        let mut checks = 0;
        for (index, colour) in output.iter().enumerate() {
            let sample = u32::try_from(index).unwrap();
            let p = UVec2::new(sample / 4 % SIZE, sample / 4 / SIZE);
            let xy = p.as_vec2() + SAMPLES[index % 4];
            let half = Vec2::new(clip.x_axis.x, clip.y_axis.y) * 1.5 / (12. - z) * 128.;
            let edge = (xy - Vec2::splat(128.)).abs() - half;
            if edge.max_element().abs() < 0.01 {
                continue;
            }
            let mut hits = clouds(reference, p, sample % 4);
            if edge.max_element() < 0. {
                hits.push(Hit::new(Source::Mesh(0, 0), depth, Vec3::ZERO, 0.5));
            }
            let expected = composite(Vec4::ZERO, 0., &mut hits);
            assert!(
                colour.abs_diff_eq(expected, 0.0005),
                "at {p:?} lane {} z {z} got {colour:?} expected {expected:?}",
                sample % 4
            );
            checks += 1;
        }
        assert!(checks > 260_000);
        let centre = output[4 * (128 * 256 + 128)];
        assert!(matches_colour(
            pixel(&shot, 256, 128, 128),
            centre.truncate() + Vec3::Y * (1. - centre.w)
        ));
        eprintln!("live_motion,{z},{checks},{centre:?}");
    }
}

fn check_edge_and_material(app: &mut App, cam: Entity, glass: Entity) {
    let clip = app.world().get::<Camera>(cam).unwrap().clip_from_view();
    *app.world_mut().get_mut::<Transform>(glass).unwrap() =
        at(1.5 + 6. / (clip.x_axis.x * 256.), 6.);
    let shot = screenshot(app, cam);
    let output = overlay(app, false);
    let i = 4 * (128 * 256 + 128);
    let a = Vec4::new(0.5, 0., 0.25, 0.75);
    let b = Vec4::new(0.25, 0., 0.125, 0.875);
    assert_eq!(&output[i..i + 4], &[a, b, a, b]);
    assert!(matches_colour(
        pixel(&shot, 256, 128, 128),
        Vec3::new(0.375, 0.1875, 0.1875)
    ));
    *app.world_mut().get_mut::<Transform>(glass).unwrap() = at(0., 6.);
    material(app, glass, |m| m.cull_mode = Some(Face::Front));
    app.update();
    assert_eq!(overlay(app, false)[i], a);
    material(app, glass, |m| {
        m.cull_mode = Some(Face::Back);
        m.base_color = Color::linear_rgba(1., 1., 1., 0.5);
    });
    app.update();
    assert_eq!(overlay(app, false)[i], b + Vec4::new(0.5, 0.5, 0.5, 0.));
    // Exercise zero-alpha cloud winners in the mixed kernel.
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Live>()
        .fades
        .fill(SurfaceFade::Uniform(0.));
    app.update();
    assert_eq!(overlay(app, false)[i], Vec4::splat(0.5));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Live>()
        .fades
        .fill(SurfaceFade::Uniform(0.5));
}

fn check_blocker(app: &mut App, cam: Entity) {
    // Black opaque wall initially in front of white glass, then between
    // glass and both arms. The same real depth must gate both producers.
    let wall = sloping_wall(app, AlphaMode::Opaque);
    *app.world_mut().get_mut::<Transform>(wall).unwrap() = at(0., 8.);
    assert!(
        (0..30).any(|_| matches_colour(pixel(&screenshot(app, cam), SIZE, 128, 128), Vec3::ZERO))
    );
    let i = 4 * (128 * 256 + 128);
    assert_eq!(overlay(app, false)[i], Vec4::ZERO);
    *app.world_mut().get_mut::<Transform>(wall).unwrap() = at(0., 4.);
    assert!(matches_colour(
        pixel(&screenshot(app, cam), SIZE, 128, 128),
        Vec3::splat(0.5)
    ));
    assert_eq!(overlay(app, false)[i], Vec4::splat(0.5));
    app.world_mut().despawn(wall);
}

fn check_resize(app: &mut App, cam: Entity, label: &str, mixed: &[u8]) {
    // Keep the old image until Bevy has rendered the replacement.
    // Mixed rendering stays enabled throughout both changes.
    for side in [320, 256] {
        supervision::admit(app, &format!("resize {side}x{side}")).unwrap();
        let old = app
            .world()
            .get::<bevy::camera::RenderTarget>(cam)
            .unwrap()
            .clone();
        let replacement = target(app, side, side);
        app.world_mut().entity_mut(cam).insert(replacement);
        let size = UVec2::splat(side);
        assert!((0..10).any(|_| {
            app.update();
            let completed = driver::completed(app);
            let world = app.sub_app(RenderApp).world();
            let live = world.resource::<Live>();
            assert_eq!(live.recorded.load(Ordering::Relaxed), completed);
            live.layout.size == size
        }));
        overlay(app, false);
        drop(old);
        supervision::admit(app, label).unwrap();
        let changed = screenshot(app, cam);
        assert_eq!(changed.len(), (side * side * 4) as usize);
        assert!(matches_colour(
            pixel(&changed, side, side / 2, side / 2),
            Vec3::new(0.75, 0.625, 0.625)
        ));
        if side == SIZE {
            identical(mixed, &changed);
        }
        overlay(app, false);
    }
}

// The sample at the centre sees a fixed pair of solid red and blue arms.
// A black pane crosses both and then the left edge moves through the pixel.
#[test]
#[ignore = "supervised live mesh, second camera, edits, resize and overflow"]
fn changing_scene() {
    let label = supervised_case();
    assert_eq!(label, "live-changes");
    let (mut app, cam) = arms();
    supervision::admit(&mut app, &label).unwrap();
    let glass = participant(&mut app, 0);
    *app.world_mut().get_mut::<Transform>(glass).unwrap() = at(0., 6.);
    app.update();
    let reference = correctness::compare_half_opacity(&mut app, cam);
    enable(&mut app, 0.5);
    check_motion(&mut app, cam, glass, &reference);
    check_edge_and_material(&mut app, cam, glass);
    check_blocker(&mut app, cam);
    let other = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut()
        .entity_mut(other)
        .insert((bevy::camera::Hdr, RenderLayers::layer(LAYER)));
    let expected = Vec3::new(0.5, 1., 0.5);
    assert!(
        (0..30)
            .any(|_| matches_colour(pixel(&screenshot(&mut app, other), 256, 128, 128), expected))
    );
    let mixed = screenshot(&mut app, cam);
    assert!(matches_colour(
        pixel(&mixed, 256, 128, 128),
        Vec3::new(0.75, 0.625, 0.625)
    ));
    // Restrict the pool to primary slots. A second coincident mesh must
    // invalidate all samples, even those from previously successful tiles.
    let duplicate = participant(&mut app, 1);
    *app.world_mut().get_mut::<Transform>(duplicate).unwrap() = at(0., 6.);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let small = world
        .resource::<RenderDevice>()
        .create_buffer(&BufferDescriptor {
            label: Some("no spill"),
            size: u64::from(TILE * TILE * 4 * 32),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    let saved = std::mem::replace(&mut world.resource_mut::<Live>().batch.nodes, small);
    let rejected = screenshot(&mut app, cam);
    overlay(&app, true);
    assert!(
        rejected
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| matches_colour(p, Vec3::Y))
    );
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Live>()
        .batch
        .nodes = saved;
    app.world_mut().despawn(duplicate);
    identical(&mixed, &screenshot(&mut app, cam));
    overlay(&app, false);
    assert!(matches_colour(
        pixel(&screenshot(&mut app, other), 256, 128, 128),
        expected
    ));
    if let Some(cache) = &app.sub_app(RenderApp).world().resource::<Live>().uploads {
        let cache = cache.lock().unwrap();
        // Edits, adding/removing a participant and stable screenshots must
        // respectively update, resize and reuse the geometry binding.
        assert!(cache.geometry.writes > 0);
        assert!(cache.geometry.allocations >= 3);
        assert!(cache.geometry.skipped > 0);
    }
    check_resize(&mut app, cam, &label, &mixed);
    disable(&mut app);
    app.world_mut().despawn(other);
    app.world_mut().despawn(glass);
    app.update();
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<Geometry>()
            .0
            .is_empty()
    );
    let cloud_only = correctness::compare_half_opacity(&mut app, cam);
    identical(&reference.image, &cloud_only.image);
    eprintln!(
        "live_changes,edges,materials,cameras,rejection,resize,cloud-only,{}",
        blake3::hash(&mixed)
    );
    driver::summary(&mut app, &label).unwrap();
}

#[test]
#[ignore = "supervised exact selection beyond eight mixed keys"]
fn mesh_in_deep_stack() {
    let label = supervised_case();
    assert_eq!(label, "live-stack");
    let mut app = setup(Path::Trial, false);
    let cam = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(cam).insert(bevy::camera::Hdr);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let mut arm = crate::plugin_tests::arm();
    for p in &mut arm.points {
        p.color = LinearRgba::RED;
    }
    let model = app.world_mut().resource_mut::<Assets<_>>().add(arm);
    for _ in 0..32 {
        owners::spawn(&mut app, model.clone(), clips.clone(), "swing", 0.);
    }
    ready(&mut app, Path::Trial, cam, 32);
    install(&mut app);
    supervision::admit(&mut app, &label).unwrap();
    let glass = participant(&mut app, 0);
    *app.world_mut().get_mut::<Transform>(glass).unwrap() =
        Transform::from_xyz(0., 1., 6.).with_scale(Vec3::splat(0.03));
    enable(&mut app, 1. / 32.);
    let image = screenshot(&mut app, cam);
    let samples = overlay(&app, false);
    let alpha = 1. - (31_f32 / 32.).powi(32);
    let expected = Vec4::new(alpha * 0.5, 0., 0., 0.5 + alpha * 0.5);
    let first = 4 * (128 * 256 + 128);
    for lane in &samples[first..first + 4] {
        assert!(
            lane.abs_diff_eq(expected, 0.0005),
            "{lane:?} vs {expected:?}"
        );
    }
    assert!(matches_colour(
        pixel(&image, SIZE, 128, 128),
        expected.truncate() + Vec3::Y * (1. - expected.w)
    ));
    eprintln!(
        "live_stack,32,{},{}",
        samples[first].w,
        blake3::hash(&image)
    );
    disable(&mut app);
    driver::summary(&mut app, &label).unwrap();
}

#[test]
fn reject_unsupported_participants() {
    let mut m = StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    };
    assert!(eligible(&m).is_ok());
    m.unlit = false;
    assert!(eligible(&m).is_err());
    m.unlit = true;
    m.alpha_mode = AlphaMode::Add;
    assert!(eligible(&m).is_err());
    m.alpha_mode = AlphaMode::Blend;
    m.specular_transmission = 0.25;
    assert!(eligible(&m).is_err());
    m.specular_transmission = 0.;
    m.base_color_texture = Some(default());
    assert!(eligible(&m).is_err());
}
