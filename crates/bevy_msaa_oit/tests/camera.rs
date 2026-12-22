//! Exercise the host-facing API without a window, render sub-app or GPU.
use bevy::{camera::Hdr, prelude::*, render::RenderApp};
use bevy_msaa_oit::{MsaaOit, MsaaOitDiagnostics, MsaaOitError, MsaaOitParticipant, MsaaOitPlugin};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(MsaaOitPlugin);
    app
}

#[test]
fn only_requested_views_are_checked() {
    let mut app = app();
    let world = app.world_mut();
    let ordinary = world.spawn(Camera3d::default()).id();
    let mesh = world.spawn(MsaaOitParticipant).id();
    let opted_in = world
        .spawn((Camera3d::default(), Hdr, Msaa::Sample4, MsaaOit::default()))
        .id();
    let other = world
        .spawn((Camera3d::default(), Hdr, Msaa::Sample2, MsaaOit::default()))
        .id();
    app.update();

    let diagnostics = app.world().resource::<MsaaOitDiagnostics>();
    assert_eq!(diagnostics.camera(ordinary), None);
    assert_eq!(diagnostics.camera(mesh), None);
    assert_eq!(diagnostics.camera(opted_in), Some(Ok(())));
    assert_eq!(
        diagnostics.camera(other),
        Some(Err(MsaaOitError::UnsupportedSamples { samples: 2 }))
    );
    assert_eq!(app.world().get::<Msaa>(other), Some(&Msaa::Sample2));
    assert!(app.get_sub_app(RenderApp).is_none());

    app.world_mut().entity_mut(opted_in).remove::<MsaaOit>();
    app.world_mut().despawn(other);
    app.update();
    let diagnostics = app.world().resource::<MsaaOitDiagnostics>();
    assert_eq!(diagnostics.camera(opted_in), None);
    assert_eq!(diagnostics.camera(other), None);
}

#[test]
fn camera_configuration_can_be_corrected_in_place() {
    let mut app = app();
    let entity = app.world_mut().spawn(MsaaOit::default()).id();
    let status = |app: &mut App| {
        app.update();
        app.world().resource::<MsaaOitDiagnostics>().camera(entity)
    };
    assert_eq!(status(&mut app), Some(Err(MsaaOitError::MissingCamera3d)));
    app.world_mut()
        .entity_mut(entity)
        .insert(Camera3d::default());
    assert_eq!(status(&mut app), Some(Err(MsaaOitError::MissingHdr)));
    app.world_mut().entity_mut(entity).insert(Hdr);
    assert_eq!(status(&mut app), Some(Err(MsaaOitError::MissingMsaa)));
    for msaa in [Msaa::Off, Msaa::Sample2, Msaa::Sample8] {
        app.world_mut().entity_mut(entity).insert(msaa);
        assert_eq!(
            status(&mut app),
            Some(Err(MsaaOitError::UnsupportedSamples {
                samples: msaa.samples()
            }))
        );
    }
    app.world_mut().entity_mut(entity).insert(Msaa::Sample4);
    assert_eq!(status(&mut app), Some(Ok(())));
}

#[test]
fn pool_must_fit_one_primary_record_per_tile_sample() {
    assert_eq!(MsaaOit::default().fragment_pool_bytes, 256 * 1024);
    let mut app = app();
    let minimum = MsaaOit::MIN_FRAGMENT_POOL_BYTES;
    assert_eq!(minimum, 32 * 1024);
    let entity = app
        .world_mut()
        .spawn((Camera3d::default(), Hdr, Msaa::Sample4))
        .id();
    for requested in [0, minimum - 1, minimum] {
        app.world_mut().entity_mut(entity).insert(MsaaOit {
            fragment_pool_bytes: requested,
        });
        app.update();
        let expected = if requested < minimum {
            Err(MsaaOitError::InsufficientPool { requested, minimum })
        } else {
            Ok(())
        };
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().camera(entity),
            Some(expected)
        );
    }
}
