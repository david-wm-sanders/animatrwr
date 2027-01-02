//! Exercise both composition paths on the same supervised camera.
use super::*;
use bevy_msaa_oit::MsaaOitError;

pub(super) fn verify(
    app: &mut App,
    camera: Entity,
    view: Entity,
    glass: Entity,
    front: Transform,
    mixed: &[u8],
) {
    // The centre sees red at Z=3 and blue at Z=-1. A coincident pane
    // follows the cloud in tie order. Moving it behind red swaps the order.
    for (z, rgb) in [
        (3., Vec3::new(0.75, 0.625, 0.625)),
        (2.99, Vec3::new(0.75, 0.375, 0.375)),
        (-6., Vec3::new(0.625, 0.25, 0.375)),
    ] {
        let mut pane = front;
        pane.translation.z = z;
        app.world_mut().entity_mut(glass).insert(pane);
        check(app, camera, view, rgb);
    }

    // Empty mesh input must take the existing compact cloud-only path.
    // Compare every byte with mixed composition through a zero-alpha pane.
    app.world_mut()
        .entity_mut(glass)
        .insert((front, Visibility::Hidden));
    let clouds = shot(app, camera, view, false);
    let handle = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(glass)
        .unwrap()
        .0
        .clone();
    let set_alpha = |app: &mut App, alpha| {
        app.world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .get_mut(&handle)
            .unwrap()
            .base_color = Color::linear_rgba(1., 1., 1., alpha);
    };
    set_alpha(app, 0.);
    app.world_mut()
        .entity_mut(glass)
        .insert(Visibility::Inherited);
    identical(
        &clouds,
        &check(app, camera, view, Vec3::new(0.5, 0.25, 0.25)),
    );
    set_alpha(app, 0.5);
    identical(mixed, &shot(app, camera, view, true));

    mesh_overflow(app, camera, view, glass, front);
    identical(
        mixed,
        &check(app, camera, view, Vec3::new(0.75, 0.625, 0.625)),
    );
    winner_overflow(app, camera, view, glass, &clouds);
    identical(
        mixed,
        &check(app, camera, view, Vec3::new(0.75, 0.625, 0.625)),
    );
}

fn rejected(app: &mut App, camera: Entity, view: Entity, mixed: bool) {
    let image = shot(app, camera, view, mixed);
    if mixed {
        assert_eq!(
            app.world()
                .resource::<MsaaOitDiagnostics>()
                .rendered(camera),
            Some(Err(MsaaOitError::Overflow))
        );
    }
    assert!(
        image
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| matches_colour(p, Vec3::Y)),
        "partial overlay survived"
    );
}

fn mesh_overflow(app: &mut App, camera: Entity, view: Entity, glass: Entity, front: Transform) {
    // Six more panes take the two clouds and original pane past eight
    // keys. All seven panes tie. Use entity order to predict the deep replay.
    let mut panes = Vec::new();
    for _ in 0..6 {
        let id = sloping_wall(app, AlphaMode::Blend);
        app.world_mut()
            .entity_mut(id)
            .insert((front, MsaaOitParticipant));
        panes.push(id);
    }
    let mut expected = Vec3::new(0.5, 0.25, 0.25);
    let mut all = panes.clone();
    all.push(glass);
    all.sort_unstable();
    for id in all {
        let colour = if panes.contains(&id) {
            Vec3::ZERO
        } else {
            Vec3::ONE
        };
        expected = (colour + expected) * 0.5;
    }
    let deep = check(app, camera, view, expected);
    // The larger pool admits several dense tiles at once. Shrink it
    // deliberately below the required coverage, then restore it.
    let large = MsaaOit {
        fragment_pool_bytes: 8 * 1024 * 1024,
    };
    app.world_mut().entity_mut(camera).insert(large);
    identical(&deep, &check(app, camera, view, expected));

    // Prove the GPU rejects an overflowing frame before the batch is read.
    // A later successful frame must not mask the earlier fault in the archive.
    let first = status::begin(app);
    app.update();
    app.world_mut().entity_mut(camera).insert(MsaaOit {
        fragment_pool_bytes: MsaaOit::MIN_FRAGMENT_POOL_BYTES,
    });
    let failed = shot(app, camera, view, true);
    assert!(
        failed
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| matches_colour(p, Vec3::Y))
    );
    app.world_mut().entity_mut(camera).insert(large);
    app.update();
    let flags = status::finish(app, first);
    let (last, rest) = flags.split_last().unwrap();
    let (start, overflows) = rest.split_first().unwrap();
    assert_eq!((*start, *last), (0, 0));
    assert!(!overflows.is_empty() && overflows.iter().all(|&flag| flag == 1));
    identical(&deep, &check(app, camera, view, expected));

    // A primary record per sample leaves no room for even a second pane.
    app.world_mut().entity_mut(camera).insert(MsaaOit {
        fragment_pool_bytes: MsaaOit::MIN_FRAGMENT_POOL_BYTES,
    });
    rejected(app, camera, view, true);
    app.world_mut()
        .entity_mut(camera)
        .insert(MsaaOit::default());
    identical(&deep, &check(app, camera, view, expected));
    for id in panes {
        app.world_mut().despawn(id);
    }
}

fn winner_overflow(app: &mut App, camera: Entity, view: Entity, glass: Entity, clouds: &[u8]) {
    // Both gather and resolve measure capacity from the binding itself.
    // Restrict it to one 8 x 8 tile, then restore the original allocation.
    let world = app.sub_app_mut(RenderApp).world_mut();
    let tiny = world
        .resource::<RenderDevice>()
        .create_buffer(&BufferDescriptor {
            label: Some("single winner tile"),
            size: u64::from(SIDE * SIDE * 4) * WinnerFormat::DepthOwner.stride(),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
    let saved = std::mem::replace(
        &mut world.get_mut::<Surfaces>(view).unwrap().scratch.winners,
        tiny,
    );
    rejected(app, camera, view, true);
    app.world_mut().entity_mut(glass).insert(Visibility::Hidden);
    rejected(app, camera, view, false);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let pool = world
        .get::<Surfaces>(view)
        .unwrap()
        .scratch
        .pool
        .as_ref()
        .unwrap();
    assert!(count(world, pool) > 1);
    world.get_mut::<Surfaces>(view).unwrap().scratch.winners = saved;
    identical(clouds, &shot(app, camera, view, false));
    app.world_mut()
        .entity_mut(glass)
        .insert(Visibility::Inherited);
}
