//! Plan 37 5C.5. Keep the job and slot directories independent of mesh bins.
use super::*;

const CLOUDS: usize = 32;
const TILE_COUNT: u32 = (256 / SIDE) * (256 / SIDE);

#[test]
fn directory_keeps_the_last_cloud_separate_from_mesh_flags() {
    let limits = WgpuLimits::default();
    let size = UVec2::splat(256);
    // Stage 4 reserved the top mask bit for mesh presence. Here every
    // job has a full tile range, even across that former boundary.
    for count in [31, 32, 33] {
        let mut layout = pack_for(
            std::iter::repeat_n(URect::from_corners(UVec2::ZERO, size), count),
            size,
            limits.max_storage_buffer_binding_size,
            WinnerFormat::DepthOwner,
        )
        .unwrap();
        let words = sparse::directory(&mut layout, SIDE, &limits).unwrap();
        assert_eq!(words, 1 + u32::try_from(count).unwrap() * TILE_COUNT);
        assert_eq!(layout.words.last().unwrap()[7], words - TILE_COUNT);
        assert_eq!(layout.pages.len(), count);
    }
}

#[test]
fn require_room_for_every_cloud_job() {
    let mut limits = WgpuLimits {
        max_storage_buffer_binding_size: 2048,
        max_buffer_size: 2048,
        ..default()
    };
    assert_eq!(size_of::<gather::Job>(), 64);
    assert!(compact::order_fits(&limits, 1, CLOUDS));
    limits.max_storage_buffer_binding_size -= 1;
    assert!(!compact::order_fits(&limits, 1, CLOUDS));
    limits.max_storage_buffer_binding_size += 1;
    limits.max_buffer_size -= 1;
    assert!(!compact::order_fits(&limits, 1, CLOUDS));
}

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
    for _ in 0..CLOUDS {
        owners::spawn(&mut app, model.clone(), clips.clone(), "swing", 0.);
    }
    ready(&mut app, Path::Trial, cam, CLOUDS);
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
    for index in [0, CLOUDS - 1] {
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
