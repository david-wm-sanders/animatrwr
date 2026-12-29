//! Supervised point-page rejection and 32-cloud stack controls.
use super::*;
use crate::render::surface::tests::oit::STACK_CLOUDS;

pub(super) fn trial() -> App {
    setup_with(Path::Trial, false, |app| {
        app.add_plugins(MsaaOitPlugin);
    })
}

#[test]
#[ignore = "supervised two-page refusal before attaching a mixed renderer"]
fn reject_split_pages() {
    let label = supervised_case();
    assert_eq!(label, "oit-pages");
    let mut app = trial();
    app.update();
    // Each arm takes 232 bytes. The pool cannot place both on one page.
    app.world_mut()
        .resource_mut::<crate::VoxelGeometryCache>()
        .pool
        .configure_renderer(256, 256);
    let (mut app, cam, _) = correctness::spawn_arms(app);
    supervision::admit(&mut app, &label).unwrap();
    assert_eq!(connect(&mut app, cam, 0.5), Err(InputError::MultiplePages));
    let world = app.sub_app(RenderApp).world();
    let view = world.resource::<Route>().view;
    assert!(world.get::<ProviderView>(view).is_none());
    assert!(world.get::<Surfaces>(view).is_none());
    assert!(app.world().get::<MsaaOit>(cam).is_none());
    driver::summary(&mut app, &label).unwrap();
}

#[test]
#[ignore = "supervised Stage 4F reference with 32 independent clouds and glass"]
fn native_stack() {
    let label = supervised_case();
    assert_eq!(label, "oit-stack");
    let mut app = trial();
    let cam = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(cam).insert(bevy::camera::Hdr);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let mut arm = crate::plugin_tests::arm();
    for point in &mut arm.points {
        point.color = LinearRgba::RED;
    }
    let model = app.world_mut().resource_mut::<Assets<_>>().add(arm);
    for _ in 0..STACK_CLOUDS {
        owners::spawn(&mut app, model.clone(), clips.clone(), "swing", 0.);
    }
    ready(&mut app, Path::Trial, cam, STACK_CLOUDS);
    supervision::admit(&mut app, &label).unwrap();
    let glass = sloping_wall(&mut app, AlphaMode::Blend);
    let front = Transform::from_xyz(0., 1., 6.).with_scale(Vec3::splat(0.03));
    app.world_mut()
        .entity_mut(glass)
        .insert((front, MsaaOitParticipant));
    let view = connect(&mut app, cam, 1. / 32.).unwrap();
    update_until(&mut app, |a| {
        a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
    });
    let transmission = (31_f32 / 32.).powi(32);
    let image = check(
        &mut app,
        cam,
        view,
        Vec3::new(1. - transmission, transmission, 0.) * 0.5,
    );
    let hash = blake3::hash(&image).to_hex();
    eprintln!("native_stack,{hash}");
    assert_eq!(
        hash.as_str(),
        "22c633ef4bfe3479b981aa5d217458732139812f964b9e68a2d9fa3d901bdb9c"
    );

    // Move glass off the centre tile. If job 32 were treated as the old
    // mesh flag, it could disappear here even if the centre above passed.
    app.world_mut()
        .entity_mut(glass)
        .insert(Transform::from_xyz(1.5, 1., 6.).with_scale(Vec3::splat(0.005)));
    let mut first = None;
    for index in [0, STACK_CLOUDS - 1] {
        let world = app.sub_app_mut(RenderApp).world_mut();
        let mut surfaces = world.get_mut::<Surfaces>(view).unwrap();
        surfaces.fades.fill(SurfaceFade::Uniform(0.));
        surfaces.fades[index] = SurfaceFade::Uniform(1.);
        let only = check(&mut app, cam, view, Vec3::X);
        if let Some(reference) = first.as_deref() {
            identical(reference, &only);
        }
        first = Some(only);
    }
    driver::summary(&mut app, &label).unwrap();
}
