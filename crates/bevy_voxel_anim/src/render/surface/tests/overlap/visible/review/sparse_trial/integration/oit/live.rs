//! Stage 5D. Compare the live mixed route with the Stage 4F probes.
use super::*;
use bevy::{
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::core_3d::Transparent3d,
    render::{Render, RenderSystems, render_phase::ViewSortedRenderPhases},
};
use bevy_msaa_oit::MsaaOitError;
use std::sync::Arc;

fn centre(image: &[u8], width: usize) -> &[u8] {
    let i = 4 * (width * (width / 2) + width / 2);
    &image[i..i + 4]
}

fn edit(app: &mut App, pane: Entity, change: impl FnOnce(&mut StandardMaterial)) {
    let id = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(pane)
        .unwrap()
        .0
        .id();
    change(
        &mut app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .get_mut(id)
            .unwrap(),
    );
}

fn arms(label: &str) -> (App, Entity) {
    let (mut app, cam, actors) = correctness::spawn_arms(limits::trial());
    supervision::admit(&mut app, label).unwrap();
    for (actor, z) in actors.into_iter().zip([2., -2.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .z = z;
    }
    app.update();
    (app, cam)
}

#[test]
#[ignore = "supervised Stage 4F intersection controls"]
fn intersections() {
    let label = supervised_case();
    assert_eq!(label, "oit-wall");
    let (mut app, cam) = arms(&label);
    // Capture the independent reference before the mixed route owns the view.
    let controls = [12., -12.].map(|eye| {
        let transform = Transform::from_xyz(0., 1., eye).looking_at(Vec3::Y, Vec3::Y);
        app.world_mut().entity_mut(cam).insert(transform);
        app.update();
        (transform, correctness::compare_half_opacity(&mut app, cam))
    });
    let pane = sloping_wall(&mut app, AlphaMode::Blend);
    app.world_mut().entity_mut(pane).insert(MsaaOitParticipant);
    let view = connect(&mut app, cam, 0.5).unwrap();
    ready_mixed(&mut app, cam);
    for blend in [true, false] {
        if !blend {
            edit(&mut app, pane, |m| m.base_color = Color::NONE);
            sloping_wall(&mut app, AlphaMode::Opaque);
        }
        for (transform, control) in &controls {
            app.world_mut().entity_mut(cam).insert(*transform);
            app.update();
            if !blend {
                assert!(
                    (0..30).any(|_| matches_colour(&screenshot(&mut app, cam)[..4], Vec3::ZERO))
                );
            }
            let image = shot(&mut app, cam, view, true);
            for x in [102, 128, 154] {
                let expected = reference::wall(&app, cam, control, x, blend);
                let i = 4 * (SIZE / 2 * SIZE + x) as usize;
                let pixel = &image[i..i + 4];
                eprintln!(
                    "intersection,{blend},{},{x},{pixel:?},{expected:?}",
                    transform.translation.z
                );
                assert!(matches_colour(pixel, expected));
            }
        }
    }
    driver::summary(&mut app, &label).unwrap();
}

fn ready_mixed(app: &mut App, cam: Entity) {
    update_until(app, |a| {
        a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
    });
}

// Withhold a queued draw for one frame to simulate a pending Bevy pipeline.
// Put it back after recording, just as Bevy's retained phase requires.
#[derive(Resource)]
struct Withhold(Entity, Option<Transparent3d>);

fn withhold(
    request: Option<ResMut<Withhold>>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    views: Query<&ExtractedView, With<Surfaces>>,
) {
    let Some(mut request) = request else { return };
    let phase = phases
        .get_mut(&views.single().unwrap().retained_view_entity)
        .unwrap();
    let key = phase
        .items
        .keys()
        .find(|(_, id)| id.id() == request.0)
        .copied()
        .unwrap();
    request.1 = phase.items.shift_remove(&key);
}

fn restore(
    request: Option<ResMut<Withhold>>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    views: Query<&ExtractedView, With<Surfaces>>,
) {
    if let Some(mut request) = request {
        phases
            .get_mut(&views.single().unwrap().retained_view_entity)
            .unwrap()
            .add_retained(request.1.take().unwrap());
    }
}

const BLACK_FRONT: Vec3 = Vec3::new(0.25, 0.125, 0.125);

fn outputs(app: &App) -> Vec<bevy::render::render_resource::BufferId> {
    bevy_msaa_oit::experimental::retained_outputs(app.sub_app(RenderApp).world())
        .map(|(_, id)| id)
        .collect()
}

fn failures(app: &mut App, cam: Entity, view: Entity, pane: Entity, reference: &[u8]) {
    let rendered = |a: &App| a.world().resource::<MsaaOitDiagnostics>().rendered(cam);
    // A selected provider with no state is different from a mesh-only view.
    // Do not invoke either producer callback or take the ordinary mesh.
    let state = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(view)
        .take::<Surfaces>()
        .unwrap();
    let ordinary = screenshot(app, cam);
    assert_eq!(outputs(app), []);
    assert_eq!(rendered(app), Some(Err(MsaaOitError::MissingProvider)));
    assert!(matches_colour(centre(&ordinary, 256), Vec3::Y * 0.5));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(view)
        .insert(state);
    identical(reference, &check(app, cam, view, BLACK_FRONT));

    app.sub_app_mut(RenderApp)
        .insert_resource(Withhold(pane, None));
    app.update();
    assert_eq!(rendered(app), Some(Err(MsaaOitError::Pending)));
    let world = app.sub_app_mut(RenderApp).world_mut();
    assert!(
        !world
            .get::<Surfaces>(view)
            .unwrap()
            .mixed
            .load(Ordering::Relaxed)
    );
    world.remove_resource::<Withhold>();
    identical(reference, &check(app, cam, view, BLACK_FRONT));

    // A nonzero depth bias is valid for Bevy but outside our material scope.
    // Both clouds must appear exactly once over the ordinary half-black pane.
    edit(app, pane, |m| m.depth_bias = 1.);
    let fallback = shot(app, cam, view, false);
    assert_eq!(outputs(app), []);
    assert_eq!(
        rendered(app),
        Some(Err(MsaaOitError::UnsupportedMesh(pane)))
    );
    assert!(matches_colour(
        centre(&fallback, 256),
        Vec3::new(0.5, 0.125, 0.25)
    ));
    edit(app, pane, |m| m.depth_bias = 0.);
    identical(reference, &check(app, cam, view, BLACK_FRONT));

    // Request one byte over the device limit. Refuse before allocating.
    let limits = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .limits();
    let limit = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let over = u32::try_from(limit).unwrap().checked_add(1).unwrap();
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: over,
    });
    let refused = shot(app, cam, view, false);
    assert_eq!(rendered(app), Some(Err(MsaaOitError::Capacity)));
    assert!(matches_colour(
        centre(&refused, 256),
        Vec3::new(0.5, 0.125, 0.25)
    ));
    app.world_mut().entity_mut(cam).insert(MsaaOit::default());
    identical(reference, &check(app, cam, view, BLACK_FRONT));
}

fn other_camera(app: &mut App, cam: Entity, view: Entity, pane: Entity, reference: &[u8]) {
    let first = outputs(app);
    assert_eq!(first.len(), 1);
    let second = camera(app, Transform::from_xyz(0., 1., 12.));
    app.world_mut()
        .entity_mut(second)
        .insert((Hdr, MsaaOit::default(), RenderLayers::layer(1)));
    app.world_mut()
        .entity_mut(pane)
        .insert(RenderLayers::layer(0).with(1));
    ready_mixed(app, second);
    let image = screenshot(app, second);
    assert!(matches_colour(centre(&image, 256), Vec3::Y * 0.5));
    identical(reference, &check(app, cam, view, BLACK_FRONT));
    let both = outputs(app);
    assert_eq!(both.len(), 2);
    assert_ne!(both[0], both[1]);
    assert!(both.contains(&first[0]));
    app.world_mut().despawn(second);
    app.world_mut().entity_mut(pane).remove::<RenderLayers>();
    identical(reference, &check(app, cam, view, BLACK_FRONT));
    assert_eq!(outputs(app), first);
}

// Request one replacement immediately after submission, before the serial
// harness waits. The old allocation must stay alive through queue completion.
#[derive(Resource)]
struct Replace(Arc<AtomicBool>);

fn replace_after_submit(world: &mut World) {
    let Some(Replace(done)) = world.remove_resource::<Replace>() else {
        return;
    };
    let view = world.resource::<Route>().view;
    let size = world.get::<Surfaces>(view).unwrap().layout.size;
    let layout = moving_layout(world.resource(), size, 2).unwrap();
    let (layout, scratch) = allocate(world, layout).unwrap();
    let mut surfaces = world.get_mut::<Surfaces>(view).unwrap();
    surfaces.layout = layout;
    let old = std::mem::replace(&mut surfaces.scratch, scratch);
    world
        .resource::<RenderQueue>()
        .on_submitted_work_done(move || {
            drop(old);
            done.store(true, Ordering::Release);
        });
}

fn resize(world: &mut World) {
    let Some(route) = world.get_resource::<Route>() else {
        return;
    };
    let view = route.view;
    let Some(surfaces) = world.get::<Surfaces>(view) else {
        return;
    };
    let size = world.get::<ExtractedView>(view).unwrap().viewport.zw();
    if surfaces.layout.size == size {
        return;
    }
    let layout = moving_layout(world.resource(), size, surfaces.fades.len()).unwrap();
    let (layout, scratch) = allocate(world, layout).unwrap();
    let mut surfaces = world.get_mut::<Surfaces>(view).unwrap();
    surfaces.layout = layout;
    surfaces.scratch = scratch;
    surfaces.standalone.take();
}

fn replacements(app: &mut App, cam: Entity, view: Entity, label: &str, reference: &[u8]) {
    let retired = Arc::new(AtomicBool::new(false));
    app.sub_app_mut(RenderApp)
        .insert_resource(Replace(Arc::clone(&retired)));
    app.update();
    assert!(retired.load(Ordering::Acquire));
    identical(reference, &check(app, cam, view, BLACK_FRONT));
    for side in [320, 256] {
        let previous = outputs(app);
        supervision::admit(app, &format!("resize {side}x{side}")).unwrap();
        let old = app
            .world()
            .get::<bevy::camera::RenderTarget>(cam)
            .unwrap()
            .clone();
        let replacement = target(app, side, side);
        app.world_mut().entity_mut(cam).insert(replacement);
        app.update();
        supervision::admit(app, label).unwrap();
        let image = shot(app, cam, view, true);
        let resized = outputs(app);
        assert_eq!(resized.len(), 1);
        assert_ne!(resized, previous);
        app.update();
        assert_eq!(outputs(app), resized);
        let width = side as usize;
        assert_eq!(image.len(), width * width * 4);
        assert!(matches_colour(centre(&image, width), BLACK_FRONT));
        if side == SIZE {
            identical(reference, &image);
        }
        drop(old);
    }
}

fn export(app: &mut App, cam: Entity, view: Entity, pane: Entity, front: Transform) {
    let clip = app.world().get::<Camera>(cam).unwrap().clip_from_view();
    let edge = front.with_translation(Vec3::new(1.5 + 6. / (clip.x_axis.x * 256.), 1., 6.));
    app.world_mut().entity_mut(pane).insert(edge);
    check(app, cam, view, Vec3::new(0.375, 0.1875, 0.1875));
    app.world_mut().get_mut::<Camera>(cam).unwrap().clear_color =
        ClearColorConfig::Custom(Color::NONE);
    let blocker = sloping_wall(app, AlphaMode::Opaque);
    app.world_mut()
        .entity_mut(blocker)
        .insert(Transform::from_xyz(-1.5, 1., 6.).with_scale(Vec3::splat(0.005)));
    let dir = std::path::PathBuf::from(std::env::var_os("RWR_GPU_GUARD").unwrap());
    let mut image = Vec::new();
    assert!((0..30).any(|_| {
        image = shot(app, cam, view, true);
        image.as_chunks::<4>().0.iter().any(|p| p[3] == 255)
    }));
    std::fs::write(dir.join("camera.rgba"), &image).unwrap();
    histogram(&image);

    // Compare with Stage 3's CPU conversion of linear, premultiplied samples.
    let linear = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            SIZE,
            SIZE,
            TextureFormat::Rgba16Float,
            None,
        ));
    app.world_mut()
        .entity_mut(cam)
        .insert(bevy::camera::RenderTarget::Image(linear.into()));
    app.update();
    let pixels = shot(app, cam, view, true);
    assert_eq!(pixels.len(), 256 * 256 * 8);
    let bytes = crate::render::surface::tests::overlap::compute::resolved_srgba(
        &pixels,
        TextureFormat::Rgba16Float,
    );
    histogram(&bytes);
    std::fs::write(dir.join("mixed.rgba"), &bytes).unwrap();
    let max_alpha = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .zip(image.as_chunks::<4>().0)
        .map(|(a, b)| a[3].abs_diff(b[3]))
        .max()
        .unwrap();
    assert!(max_alpha <= 1, "alpha delta {max_alpha}");
    for alpha in [0, 64, 128, 191, 255] {
        assert!(
            bytes.as_chunks::<4>().0.iter().any(|p| p[3] == alpha),
            "missing {alpha}"
        );
    }
}

fn histogram(bytes: &[u8]) {
    let mut values = std::collections::BTreeMap::new();
    for p in bytes.as_chunks::<4>().0 {
        *values.entry(p[3]).or_insert(0_u32) += 1;
    }
    eprintln!("alpha,{values:?}");
}

#[test]
#[ignore = "supervised live mixed view lifecycle and rejection"]
fn changes() {
    let label = supervised_case();
    assert_eq!(label, "oit-live");
    let (mut app, cam) = arms(&label);
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        (
            (resize, withhold).in_set(RenderSystems::PrepareResources),
            (replace_after_submit, restore)
                .after(RenderSystems::Render)
                .before(RenderSystems::Cleanup),
        ),
    );
    let pane = sloping_wall(&mut app, AlphaMode::Blend);
    let front = Transform::from_xyz(0., 1., 6.).with_scale(Vec3::splat(0.03));
    app.world_mut()
        .entity_mut(pane)
        .insert((front, MsaaOitParticipant));
    let view = connect(&mut app, cam, 0.5).unwrap();
    ready_mixed(&mut app, cam);
    let image = check(&mut app, cam, view, BLACK_FRONT);
    failures(&mut app, cam, view, pane, &image);
    other_camera(&mut app, cam, view, pane, &image);
    replacements(&mut app, cam, view, &label, &image);
    export(&mut app, cam, view, pane, front);
    driver::summary(&mut app, &label).unwrap();
}
