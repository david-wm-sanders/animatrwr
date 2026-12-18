use super::*;
use crate::plugins::viewer::ViewerStartup;
use rwr_catalog::integration::{CatalogLoading, PackageRequest};
use std::{fs, time::Duration};

fn fixture(startup: ViewerStartup) -> App {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("media/packages/vanilla/models");
    fs::create_dir_all(dir.join("nested")).unwrap();
    let model = include_str!("../../../assets/soldier_agent_female_xmas.model");
    for file in ["soldier_agent_female.xml", "other.xml", "nested/twin.xml"] {
        fs::write(dir.join(file), model).unwrap();
    }
    // A rejected sibling must still make a bare stem ambiguous.
    fs::write(dir.join("twin.xml"), "<model><skeleton><stick>").unwrap();
    let animation = include_str!("../../../assets/soldier.animations")
        .replace("<animations>", "")
        .replace("</animations>", "")
        .replace("speed=\"1.000000\"", "speed=\"2.000000\"");
    let run = animation.replace("dancing, flossing", "Run");
    let other = run.replace("Run", "RUN");
    let still = run
        .replace("Run", "still")
        .replace("loop=\"1\"", "loop=\"0\"");
    fs::write(
        dir.join("soldier_animations.xml"),
        format!("<animations>{run}{other}{still}</animations>"),
    )
    .unwrap();
    let mut app = App::new();
    let mut package = PackageRequest::default();
    package.discovery.rwr_dir = Some(root.path().to_owned());
    package.configure(&mut app).unwrap();
    app.insert_resource(startup)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(50),
        ));
    let mut app = start_viewer(app);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !app.world().resource::<CatalogLoading>().finished {
        assert!(app.world().contains_resource::<ViewerStartup>());
        app.update();
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(!app.world().contains_resource::<ViewerStartup>());
    app
}

fn selected(world: &World) -> (&str, &AnimationPlayer) {
    let selection = world.resource::<ViewerSelection>();
    let name = &world.resource::<LoadedCatalog>().models[selection.active].0;
    (name, world.get(selection.character.unwrap()).unwrap())
}

#[test]
fn explicit_selection_resolves_before_filtering_and_never_substitutes() {
    for (model, clip) in [
        ("twin", "still"),
        ("twin.xml", "still"),
        ("missing", "still"),
        ("other", "missing"),
        ("other", "run"),
    ] {
        let app = fixture(ViewerStartup {
            model: Some(model.into()),
            animation: Some(clip.into()),
            ..default()
        });
        assert_eq!(app.should_exit(), Some(AppExit::error()), "{model} {clip}");
        assert!(
            app.world()
                .resource::<ViewerSelection>()
                .character
                .is_none()
        );
    }
    let app = fixture(ViewerStartup {
        model: Some("nested/twin.xml".into()),
        animation: Some("Run".into()),
        ..default()
    });
    let (name, player) = selected(app.world());
    assert_eq!((name, player.clip_name.as_str()), ("twin", "Run"));
}

#[test]
fn held_pose_resumes_and_does_not_override_picker_or_grid() {
    let mut app = fixture(ViewerStartup {
        model: Some("OTHER".into()),
        animation: Some("0".into()),
        time: 0.35,
        paused: true,
    });
    for _ in 0..2 {
        let (name, player) = selected(app.world());
        assert_eq!((name, player.clip_name.as_str()), ("other", "0"));
        assert!(!player.playing);
        assert!((player.time - 0.7).abs() < 1e-6);
        app.update();
    }
    press_shortcut(app.world_mut(), KeyCode::Space);
    let player = selected(app.world()).1;
    assert!(player.playing);
    assert!((player.time - 0.8).abs() < 1e-6);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::KeyS, "soldier_agent_female");
    type_key(&mut app, KeyCode::Enter, "");
    for _ in 0..2 {
        press_shortcut(app.world_mut(), KeyCode::KeyX);
    }
    assert_eq!(selected(app.world()).0, "soldier_agent_female");
}

#[test]
fn initial_clock_wraps_or_stops_before_the_first_tick() {
    let mut app = fixture(ViewerStartup {
        animation: Some("Run".into()),
        time: 1.5,
        ..default()
    });
    let (name, player) = selected(app.world());
    assert_eq!(name, "soldier_agent_female");
    assert!(player.playing);
    assert!((player.time - 0.55).abs() < 1e-5);
    app.update();
    assert!((selected(app.world()).1.time - 0.65).abs() < 1e-5);

    let mut app = fixture(ViewerStartup {
        time: 10.,
        ..default()
    });
    let (_, player) = selected(app.world());
    assert_eq!(player.clip_name, "still");
    assert!(!player.playing);
    assert!((player.time - 2.45).abs() < 1e-5);
    press_shortcut(app.world_mut(), KeyCode::Space);
    assert!(selected(app.world()).1.time < 0.11);
}

#[test]
fn permanent_demo_accepts_playback_but_never_impersonates_a_missing_model() {
    for (model, exit) in [(None, None), (Some("missing"), Some(AppExit::error()))] {
        let mut app = embedded_viewer_with(App::new(), |app| {
            app.insert_resource(ViewerStartup {
                model: model.map(str::to_owned),
                animation: Some("0".into()),
                time: 0.35,
                paused: true,
            });
        });
        assert_eq!(app.should_exit(), exit);
        let world = app.world_mut();
        assert!(!world.contains_resource::<ViewerStartup>());
        if exit.is_none() {
            let player = world.query::<&AnimationPlayer>().single(world).unwrap();
            assert!(!player.playing);
            assert!((player.time - 0.35).abs() < 1e-6);
        }
    }
}

#[test]
#[ignore = "requires installed vanilla assets and a graphics adapter"]
fn installed_panda_matches_photographrwr_shot() {
    use crate::plugins::photographrwr::{
        PhotoRequest, PhotographrwrPlugin, PreparedPhoto, Sampling,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let mut package = PackageRequest::default();
    package.discovery.rwr_dir = std::env::var_os("RWR_DIR").map(Into::into);
    let mut viewer = App::new();
    package.configure(&mut viewer).unwrap();
    viewer.insert_resource(ViewerStartup {
        model: Some("costume_panda".into()),
        animation: Some("running".into()),
        time: 0.35,
        paused: true,
    });
    let viewer = external_viewer(viewer);
    let world = viewer.world();
    let (name, player) = selected(world);
    assert_eq!(
        (name, player.clip_name.as_str()),
        ("costume_panda", "running")
    );
    assert!(!player.playing);
    let id = world.resource::<ViewerSelection>().character.unwrap();
    let expected = world.get::<SkeletonData>(id).unwrap().clone();
    drop(viewer);

    // Compare the two actual pose evaluations before their different cameras
    // and backgrounds make a pixel comparison meaningless.
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("panda.png");
    let mut photo = App::new();
    package.configure(&mut photo).unwrap();
    photo
        .insert_resource(PhotoRequest {
            model: Some("costume_panda".into()),
            animation: "running".into(),
            sampling: Sampling::Pose(0.35),
            output: output.clone(),
            overwrite: false,
            width: 256,
            height: 256,
            yaw: 0.,
            pitch: 0.,
            roll: 0.,
            zoom: 1.,
            fov: 45.,
            padding: 5.,
            distance: None,
            target: None,
            skeleton: default(),
            joint_markers: false,
        })
        .add_plugins(PhotographrwrPlugin);
    let matched = Arc::new(AtomicBool::new(false));
    let observed = matched.clone();
    photo.add_systems(
        Last,
        move |prepared: Option<Res<PreparedPhoto>>, poses: Query<&SkeletonData>| {
            if let Some(PreparedPhoto::Character(entity)) = prepared.as_deref() {
                let pose = poses.get(*entity).unwrap();
                assert_eq!(pose.particle_positions, expected.particle_positions);
                assert_eq!(pose.skin_matrices, expected.skin_matrices);
                observed.store(true, Ordering::Relaxed);
            }
        },
    );
    assert_eq!(photo.run(), AppExit::Success);
    assert!(output.is_file() && matched.load(Ordering::Relaxed));
}
