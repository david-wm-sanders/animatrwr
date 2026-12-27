//! Deliberately interrupt private preparation while the ordinary draw is valid.
use super::{super::ownership::freeze_set, *};
use crate::{BillboardCapture, plugin_tests, render::skinning};
use bevy::render::RenderSystems;

// Withhold the real posed bindings only while the private path is checked.
// Restore them before the opaque draw so we test the route decision in isolation.
#[derive(Resource, Default)]
struct Missing(Option<skinning::Prepared>);

fn withhold(mut state: ResMut<Missing>, mut prepared: ResMut<skinning::Prepared>) {
    state.0 = Some(std::mem::take(&mut *prepared));
}

fn restore(mut state: ResMut<Missing>, mut prepared: ResMut<skinning::Prepared>) {
    *prepared = state.0.take().unwrap();
}

fn fixture() -> (App, Entity, Entity) {
    let mut app = headless();
    let image = target(&mut app, 256, 256);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            image,
            Msaa::Sample4,
            Transform::from_xyz(0., 1., 12.),
        ))
        .id();
    let root = plugin_tests::spawn_paused_arm(app.world_mut());
    owners::wait_for_draws(&mut app, camera, 1);
    (app, camera, root)
}

fn request(app: &mut App, camera: Entity, actor: Entity) {
    app.world_mut()
        .entity_mut(camera)
        .insert(VoxelSurfaceOpacity::uniform(actor, 0.5));
}

fn active(app: &App, camera: Entity) -> bool {
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    surfaces(app)
        .views
        .get(&view)
        .is_some_and(|p| !p.ready.is_empty())
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn cold_or_missing_private_bindings_keep_the_opaque_draw() {
    let (mut app, camera, root) = fixture();
    let ordinary = capture(&mut app, camera);
    request(&mut app, camera, root);
    // The two new pipeline IDs are queued during this first freeze.
    app.update();
    assert!(!active(&app, camera));
    let report = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(camera)
        .unwrap();
    assert_eq!((report.submitted(), report.calls), (1, 1));
    update_until(&mut app, |app| active(app, camera));
    let faded = capture(&mut app, camera);
    assert_ne!(ordinary, faded);

    let render = app.sub_app_mut(RenderApp);
    render.insert_resource(Missing::default()).add_systems(
        Render,
        (
            withhold.after(RenderSystems::Prepare).before(freeze_set()),
            restore.after(freeze_set()).before(RenderSystems::Render),
        )
            .run_if(resource_exists::<Missing>),
    );
    assert_unchanged(&mut app, camera, &ordinary);
    assert!(!active(&app, camera));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<Missing>();
    assert_unchanged(&mut app, camera, &faded);
    assert!(active(&app, camera));

    for _ in 0..5 {
        app.world_mut()
            .entity_mut(camera)
            .remove::<VoxelSurfaceOpacity>();
        assert_unchanged(&mut app, camera, &ordinary);
        assert!(surfaces(&app).views.is_empty());
        request(&mut app, camera, root);
        assert_unchanged(&mut app, camera, &faded);
        assert!(active(&app, camera));
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn unsupported_surface_releases_attachments_and_restores_the_same_sweep() {
    let (mut app, camera, root) = fixture();
    let ordinary = capture(&mut app, camera);
    app.world_mut()
        .entity_mut(camera)
        .insert(VoxelSurfaceOpacity {
            character: root,
            fade: SurfaceFade::Sweep {
                progress: 0.5,
                bottom: 0.,
                top: 55.,
                width: 165.,
                padding: 6.,
            },
        });
    update_until(&mut app, |app| active(app, camera));
    let faded = capture(&mut app, camera);
    assert_ne!(faded, ordinary);

    // Simulate a device that can draw compute billboards but lacks one of
    // the private MSAA formats. Leave the camera and its request in place.
    let limit = surfaces(&app).limit;
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Surfaces>()
        .limit = 0;
    assert_unchanged(&mut app, camera, &ordinary);
    assert!(surfaces(&app).views.is_empty());
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Surfaces>()
        .limit = limit;
    update_until(&mut app, |app| active(app, camera));
    assert_unchanged(&mut app, camera, &faded);
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn inactive_resized_and_capture_views_recover_independently() {
    let (mut app, camera, root) = fixture();
    let ordinary = capture(&mut app, camera);
    request(&mut app, camera, root);
    update_until(&mut app, |app| active(app, camera));
    let faded = capture(&mut app, camera);

    // A frozen F12 view must ignore even an accidental surface request.
    let draw = app.world().get::<Children>(root).unwrap()[0];
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(view)
        .insert(BillboardCapture::new(draw));
    assert_unchanged(&mut app, camera, &ordinary);
    assert!(surfaces(&app).views.is_empty());
    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(view)
        .remove::<BillboardCapture>();
    assert_unchanged(&mut app, camera, &faded);

    // Simulate suspension without creating an OS window.
    app.world_mut().get_mut::<Camera>(camera).unwrap().is_active = false;
    app.update();
    assert!(surfaces(&app).views.is_empty());
    app.world_mut().get_mut::<Camera>(camera).unwrap().is_active = true;
    update_until(&mut app, |app| active(app, camera));
    assert_unchanged(&mut app, camera, &faded);

    // The windowless equivalent of a minimised surface. Bevy must skip
    // extraction rather than attempting to create a zero-sized texture.
    app.world_mut()
        .entity_mut(camera)
        .insert(RenderTarget::None { size: UVec2::ZERO });
    app.update();
    assert_eq!(
        app.world()
            .get::<Camera>(camera)
            .unwrap()
            .physical_target_size(),
        Some(UVec2::ZERO)
    );
    assert!(surfaces(&app).views.is_empty());
    // Recreate the image so Bevy receives the resize event on restoration.
    let restored = target(&mut app, 256, 256);
    app.world_mut().entity_mut(camera).insert(restored);
    update_until(&mut app, |app| active(app, camera));
    assert_unchanged(&mut app, camera, &faded);

    let image = target(&mut app, 384, 256);
    app.world_mut().entity_mut(camera).insert(image);
    update_until(&mut app, |a| {
        active(a, camera)
            && a.world()
                .get::<Camera>(camera)
                .unwrap()
                .physical_target_size()
                == Some(UVec2::new(384, 256))
    });
    let resized = capture(&mut app, camera);
    assert_eq!(resized.len(), 384 * 256 * 4);
    app.world_mut().entity_mut(camera).insert(Msaa::Off);
    owners::wait_for_draws(&mut app, camera, 1);
    let fallback = capture(&mut app, camera);
    assert!(surfaces(&app).views.is_empty());
    app.world_mut()
        .entity_mut(camera)
        .remove::<VoxelSurfaceOpacity>();
    assert_unchanged(&mut app, camera, &fallback);
    app.world_mut().entity_mut(camera).insert(Msaa::Sample4);
    request(&mut app, camera, root);
    assert_unchanged(&mut app, camera, &resized);
    app.world_mut().despawn(camera);
    app.update();
    assert!(surfaces(&app).views.is_empty());
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn replacement_draw_cannot_inherit_a_stale_request() {
    let (mut app, camera, root) = fixture();
    request(&mut app, camera, root);
    update_until(&mut app, |a| active(a, camera));
    let old = capture(&mut app, camera);
    app.world_mut().despawn(root);
    let mut arm = plugin_tests::arm();
    for point in &mut arm.points {
        point.color = LinearRgba::RED;
    }
    let model = app
        .world_mut()
        .resource_mut::<Assets<bevy_rwr_assets::VoxelModelAsset>>()
        .add(arm);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<bevy_rwr_assets::VoxelAnimationAsset>>()
        .add(plugin_tests::clips());
    let next = owners::spawn(&mut app, model, clips, "swing", 0.);
    app.update();
    owners::wait_for_draws(&mut app, camera, 1);
    assert!(surfaces(&app).views.is_empty());
    let baseline = capture(&mut app, camera);
    app.world_mut()
        .entity_mut(camera)
        .remove::<VoxelSurfaceOpacity>();
    assert_unchanged(&mut app, camera, &baseline);
    request(&mut app, camera, next);
    update_until(&mut app, |a| active(a, camera));
    let new = capture(&mut app, camera);
    assert_ne!(new, old);
    assert_ne!(new, baseline);
}
