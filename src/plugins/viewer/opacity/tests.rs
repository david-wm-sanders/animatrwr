use super::*;
use bevy_voxel_anim::components::AnimationPlayer;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-7, "{actual} vs {expected}");
}

#[test]
fn presets_match_the_original_ramp_and_retrace_the_same_curve() {
    for (seconds, first_quarter_second) in [(2, 1.0 / 14.0), (5, 1.0 / 38.0)] {
        let mut preview = Preview::default();
        preview.apply(OpacityAction::Duration(Duration::from_secs(seconds)));
        preview.apply(OpacityAction::FadeIn);
        let mut samples = Vec::new();
        let tick = Duration::from_millis(25);
        for _ in 0..seconds * 40 {
            samples.push(preview.progress());
            preview.advance(tick);
        }
        close(samples[0], 0.0);
        close(samples[10], first_quarter_second);
        close(samples[samples.len() / 2], 0.5);
        close(samples[samples.len() - 10], 1.0 - first_quarter_second);
        assert!(samples.windows(2).all(|pair| pair[0] < pair[1]));
        close(preview.progress(), 1.0);
        assert!(preview.motion == Motion::Held);
        preview.apply(OpacityAction::FadeOut);
        for expected in samples.into_iter().rev() {
            preview.advance(tick);
            close(preview.progress(), expected);
        }
        assert!(preview.motion == Motion::Held);
    }
}

#[test]
fn reversing_inside_the_ramp_and_retiming_keep_the_same_progress() {
    let mut preview = Preview::default();
    preview.apply(OpacityAction::FadeOut);
    preview.advance(Duration::ZERO);
    preview.advance(Duration::from_millis(50));
    let first = preview.progress();
    assert!(first < 1.0);
    preview.advance(Duration::from_millis(100));
    let second = preview.progress();
    preview.apply(OpacityAction::FadeIn);
    close(preview.progress(), second);
    preview.advance(Duration::from_millis(100));
    close(preview.progress(), first);
    preview.apply(OpacityAction::Duration(Duration::from_secs(2)));
    close(preview.progress(), first);
    preview.apply(OpacityAction::Easing(Duration::ZERO));
    close(preview.progress(), first);
    preview.advance(Duration::from_secs(20));
    close(preview.progress(), 1.0);
    assert!(preview.motion == Motion::Held);
}

#[test]
fn scrub_holds_the_actual_fraction_in_both_modes() {
    let mut preview = Preview::default();
    for ramp in [0, 250, 5000] {
        preview.apply(OpacityAction::Easing(Duration::from_millis(ramp)));
        for value in [0.0, 0.01, 0.4, 0.5, 0.99, 1.0] {
            preview.apply(OpacityAction::Scrub(value));
            preview.advance(Duration::from_secs(10));
            assert_eq!(
                preview.fade(),
                SurfaceFade::Sweep {
                    progress: value,
                    bottom: 0.0,
                    top: 55.0,
                    width: 165.0,
                    padding: 6.0,
                }
            );
            preview.apply(OpacityAction::Mode(OpacityMode::Uniform));
            assert_eq!(preview.fade(), SurfaceFade::Uniform(value));
            preview.apply(OpacityAction::Mode(OpacityMode::Sweep));
            preview.apply(OpacityAction::FadeOut);
            close(preview.progress(), f64::from(value));
        }
    }
    preview.apply(OpacityAction::Width(1.5));
    preview.apply(OpacityAction::Padding(0.0));
    preview.apply(OpacityAction::Scrub(1.2));
    preview.apply(OpacityAction::Scrub(f32::NAN));
    preview.apply(OpacityAction::Width(0.0));
    preview.apply(OpacityAction::Padding(-1.0));
    assert_eq!(
        preview.fade(),
        SurfaceFade::Sweep {
            progress: 1.0,
            bottom: 0.0,
            top: 55.0,
            width: 82.5,
            padding: 0.0,
        }
    );
}

fn viewer() -> App {
    let mut app = App::new();
    app.insert_resource(VoxelRenderPreferences::new(
        VoxelPath::ComputeDirect,
        default(),
    ))
    .init_resource::<ViewerSelection>()
    .init_resource::<ViewerMode>()
    .init_resource::<Time<Real>>();
    register(&mut app);
    app
}

#[test]
fn paused_demo_fades_on_real_time_and_only_on_the_viewer_camera() {
    let mut app = App::new();
    app.insert_resource(VoxelRenderPreferences::new(
        VoxelPath::ComputeDirect,
        default(),
    ));
    let mut app = super::super::tests::embedded_viewer(app);
    let world = app.world_mut();
    let actor = world
        .query_filtered::<Entity, With<DemoCharacter>>()
        .single(world)
        .unwrap();
    world.get_mut::<AnimationPlayer>(actor).unwrap().playing = false;
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    let other = world.spawn(Camera3d::default()).id();
    assert!(world.get::<VoxelSurfaceOpacity>(camera).is_none());
    world.write_message(OpacityAction::FadeOut);
    app.update();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_millis(2500),
    ));
    app.update();
    let world = app.world_mut();
    let effect = world.get::<VoxelSurfaceOpacity>(camera).unwrap();
    assert_eq!(effect.character, actor);
    assert!(matches!(
        effect.fade,
        SurfaceFade::Sweep { progress: 0.5, .. }
    ));
    assert!(!world.get::<AnimationPlayer>(actor).unwrap().playing);
    assert!(world.get::<VoxelSurfaceOpacity>(other).is_none());
    world.write_message(OpacityAction::Off);
    app.update();
    assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
}

#[test]
fn preview_is_scoped_to_one_selected_character_in_single_view() {
    let mut app = viewer();
    let camera = app.world_mut().spawn(ViewerCamera).id();
    let actor = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<ViewerSelection>().character = Some(actor);
    app.world_mut()
        .write_message(OpacityAction::Mode(OpacityMode::Uniform));
    app.world_mut().write_message(OpacityAction::Scrub(0.3));
    app.update();
    assert_eq!(
        app.world().get::<VoxelSurfaceOpacity>(camera),
        Some(&VoxelSurfaceOpacity::uniform(actor, 0.3))
    );

    let other = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<ViewerSelection>().character = Some(other);
    // An event queued for the old root must not start the replacement hidden.
    app.world_mut().write_message(OpacityAction::Scrub(0.));
    app.update();
    assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
    app.world_mut().write_message(OpacityAction::FadeIn);
    app.update();
    assert_eq!(
        app.world()
            .get::<VoxelSurfaceOpacity>(camera)
            .unwrap()
            .character,
        other
    );
    app.insert_resource(ViewerMode::StressTest);
    app.update();
    assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
}

#[test]
fn other_paths_and_timed_benchmarks_ignore_preview_actions() {
    let mut app = viewer();
    let camera = app.world_mut().spawn(ViewerCamera).id();
    app.world_mut().spawn(DemoCharacter);
    for path in [
        VoxelPath::VertexDirect,
        VoxelPath::ComputeIndirect,
        VoxelPath::GpuIndirect,
        VoxelPath::ComputeDirect,
    ] {
        if path == VoxelPath::ComputeDirect {
            app.init_resource::<BenchmarkProgress>();
        }
        app.insert_resource(VoxelRenderPreferences::new(path, default()));
        app.world_mut().write_message(OpacityAction::FadeIn);
        app.update();
        assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
    }
}
