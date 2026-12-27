//! 9.6B.2: a fallback may keep the camera visible, but cannot qualify
//! a strict compute sample. Check delivery before accepting any image.
use super::*;
use crate::VoxelFallback;

fn delivery(
    selected: Route,
    composed: bool,
    expected: usize,
    submitted: usize,
    policy: VoxelFallback,
) -> Result<Route, &'static str> {
    match (selected, composed, expected, submitted) {
        (Route::Resident, true, 1, 0) => Ok(selected),
        (Route::Billboards(reason), false, 1, 1) => match policy {
            VoxelFallback::Allow => Ok(selected),
            VoxelFallback::RequireRequested => Err(reason),
        },
        _ => Err("incomplete or conflicting delivery"),
    }
}

#[test]
fn strict_requires_one_complete_replacement() {
    for (composed, expected, submitted) in [(false, 1, 0), (true, 1, 1), (true, 0, 0), (true, 2, 0)]
    {
        assert!(
            delivery(
                Route::Resident,
                composed,
                expected,
                submitted,
                VoxelFallback::RequireRequested
            )
            .is_err()
        );
    }
    let pending = Route::Billboards("input pending");
    assert!(delivery(pending, false, 1, 0, VoxelFallback::Allow).is_err());
    assert!(delivery(pending, true, 1, 1, VoxelFallback::Allow).is_err());
    assert_eq!(
        delivery(pending, false, 1, 1, VoxelFallback::RequireRequested),
        Err("input pending")
    );
}

#[test]
fn packed_and_subgroup_requirements_are_independent() {
    let packed = Features::SHADER_INT64
        | Features::SHADER_INT64_ATOMIC_ALL_OPS
        | Features::SHADER_INT64_ATOMIC_MIN_MAX;
    let required = packed | Features::SUBGROUP;
    assert_eq!(check_features(required), Ok(()));
    for feature in packed.iter() {
        assert_eq!(
            check_features(required - feature),
            Err(Route::Billboards("requires packed traversal"))
        );
    }
    assert_eq!(
        check_features(packed),
        Err(Route::Billboards("requires subgroups"))
    );
}

// Inspect the just-rendered camera before another update can replace its
// commands. The next extraction publishes counts for precisely this frame.
pub(super) fn inspect(app: &mut App, cam: Entity, expected: Route) {
    let id = render_id(app, cam);
    let selected = route(app, cam);
    assert_eq!(selected, expected);
    let world = app.sub_app(RenderApp).world();
    let frame = world.get::<Frame>(id);
    assert_eq!(world.get::<TrialSurface>(id).is_some(), frame.is_some());
    let composed = frame.is_some_and(|f| f.commands.lock().unwrap().is_none());
    assert_eq!(composed, frame.is_some());
    let previous = *app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(cam)
        .unwrap();
    app.update();
    let report = app
        .world()
        .resource::<VoxelRenderStatus>()
        .view(cam)
        .unwrap();
    assert_eq!(report.generation, previous.generation);
    assert_eq!(report.frame, previous.frame + 1);
    let accept = |policy| {
        delivery(
            selected,
            composed,
            report.expected,
            report.submitted(),
            policy,
        )
    };
    assert_eq!(accept(VoxelFallback::Allow), Ok(expected));
    let strict = accept(VoxelFallback::RequireRequested);
    assert_eq!(
        strict,
        match expected {
            Route::Billboards(reason) => Err(reason),
            _ => Ok(Route::Resident),
        }
    );
    eprintln!(
        "delivery,{},{selected:?},submitted={},strict={strict:?}",
        report.frame,
        report.submitted()
    );
}

fn size(app: &mut App, cam: Entity, width: u32, height: u32) {
    app.world_mut().get_mut::<BevyCamera>(cam).unwrap().viewport =
        Some(viewport(16, 8, width, height));
}

fn fallback(app: &mut App, cam: Entity, expected: Route) {
    app.update();
    inspect(app, cam, expected);
    let actual = read(app, cam, expected, false);
    let disabled = Route::Billboards("disabled");
    app.world_mut().entity_mut(cam).insert(disabled);
    assert!(
        read(app, cam, disabled, false) == actual,
        "{expected:?} changed fallback pixels"
    );
    app.world_mut().entity_mut(cam).insert(Route::Resident);
}

fn exercise_failures(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK));
    let (model, clip) = running_cowboy();
    spawn_actor(app, model, clip, 0.);
    let cam = camera_on(
        app,
        0,
        viewport(16, 8, 641, 480),
        Vec3::Z * 100.,
        UVec2::new(672, 512),
    );
    app.world_mut()
        .entity_mut(cam)
        .insert(Route::Billboards("disabled"));
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .is_some_and(|r| r.submitted() == 1)
    });
    app.world_mut().entity_mut(cam).insert(Route::Resident);
    let disabled = std::env::var("RWR_STRATEGY_DISABLE").ok();
    let world = app.sub_app(RenderApp).world();
    assert_eq!(world.contains_resource::<Host>(), disabled.is_none());
    if let Some(mode) = disabled {
        size(app, cam, 640, 480);
        fallback(
            app,
            cam,
            Route::Billboards(if mode == "waves" {
                "requires subgroups"
            } else {
                "requires packed traversal"
            }),
        );
        assert!(
            app.sub_app(RenderApp)
                .world()
                .resource::<Views>()
                .states
                .is_empty()
        );
        return;
    }

    check_capacity(app, cam);
    let baseline = resident(app, cam);
    check_attachments(app, cam, &baseline);
}

fn check_capacity(app: &mut App, cam: Entity) {
    let budget = |app: &mut App, value| {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<Views>()
            .budget = value;
    };
    budget(app, Some(Capacity::SHARED_BYTES));
    fallback(app, cam, admission::BUDGET);
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<Views>()
            .states
            .is_empty()
    );
    budget(app, None);
    app.update();
    inspect(app, cam, Route::Billboards("warming view"));
    inspect(app, cam, Route::Resident);
    let baseline = resident(app, cam);
    size(app, cam, 640, 481);
    // Only one view fits this allowance. Retain the old buffers on refusal.
    let held = &app.sub_app(RenderApp).world().resource::<Views>().states[&render_id(app, cam)];
    let original = held.runner.stream.saved.id();
    let limit = admission::charge([held.reservation.unwrap()], u64::MAX).unwrap();
    budget(app, Some(limit));
    fallback(app, cam, admission::BUDGET);
    size(app, cam, 641, 480);
    assert!(resident(app, cam) == baseline);
    assert_eq!(
        app.sub_app(RenderApp).world().resource::<Views>().states[&render_id(app, cam)]
            .runner
            .stream
            .saved
            .id(),
        original
    );
    budget(app, None);
    size(app, cam, 640, 481);
    update_until(app, |app| route(app, cam) == Route::Resident);
    inspect(app, cam, Route::Resident);
}

fn check_attachments(app: &mut App, cam: Entity, baseline: &[u8]) {
    let usage = app
        .world()
        .get::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages;
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages = wgpu::TextureUsages::RENDER_ATTACHMENT.into();
    fallback(app, cam, Route::Billboards("depth is not sampleable"));
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages = usage;
    assert!(resident(app, cam) == baseline);

    // Let the new billboard pipeline finish before testing the fallback.
    app.world_mut()
        .entity_mut(cam)
        .insert((Msaa::Off, Route::Billboards("disabled")));
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .is_some_and(|r| r.submitted() == 1)
    });
    app.world_mut().entity_mut(cam).insert(Route::Resident);
    fallback(app, cam, Route::Billboards("requires 4x MSAA"));
    app.world_mut().entity_mut(cam).insert(Msaa::Sample4);
    assert!(resident(app, cam) == baseline);
    inspect(app, cam, Route::Resident);
}

#[test]
#[ignore = "Supervise with full features, RWR_STRATEGY_DISABLE=waves and packed separately"]
fn verify_bevy_resident_failures() {
    resident_case(exercise_failures);
}
