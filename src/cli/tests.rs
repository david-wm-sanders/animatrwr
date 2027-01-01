use super::{Command, CommandLine, Request, packages::Packages, parse_from, render::Render};
use crate::{ViewerMode, ViewerRequest};
use animatrwr::plugins::photographrwr::{Sampling, SkeletonMode};
use animatrwr::plugins::viewer::{
    AnimationViewer, BenchmarkPreset, LabBenchPlugin, PartialGrid, ShowRotationCycle,
    ViewerLanguage, ViewerStartup,
    settings::{SettingsSource, ViewerPreferences, ViewerSettings},
};
use bevy::prelude::App;
use bevy_voxel_anim::{RotationMethod, RotationSettings};
use clap::error::ErrorKind;
use std::{ffi::OsString, path::PathBuf};

#[test]
fn command_tree_is_consistent() {
    CommandLine::tree().debug_assert();
}

fn viewer(args: &str) -> ViewerRequest {
    viewer_with_root(args, || None)
}

fn viewer_with_root(args: &str, root: impl FnOnce() -> Option<PathBuf>) -> ViewerRequest {
    let Request::Viewer(request) = super::parse_with_root(
        std::iter::once("animatrwr").chain(args.split_whitespace()),
        root,
    )
    .unwrap() else {
        panic!("expected viewer or benchmark")
    };
    request
}

#[test]
fn legacy_compaction_switch_only_applies_to_medium_indirect_benchmarks() {
    for args in [
        "view --graphics medium --submission indirect",
        "benchmark",
        "benchmark --graphics medium --submission gpu-indirect",
        "benchmark --graphics medium --submission direct",
        "benchmark --graphics high",
        "benchmark --graphics high --submission indirect",
    ] {
        assert!(
            parse_from(format!("animatrwr {args} --compact-voxels").split_whitespace()).is_err()
        );
    }
    let args = "benchmark --headless --graphics medium --submission indirect --compact-voxels";
    let legacy = viewer(args);
    assert_eq!(legacy.requested, ("medium", "indirect"));
    assert_eq!(
        legacy.preferences,
        viewer("benchmark --headless --graphics high").preferences
    );
}

#[test]
fn graphics_selection_is_shared_and_validated() {
    use bevy_voxel_anim::{VoxelFallback, VoxelPath};
    assert_eq!(viewer("").preferences.path(), VoxelPath::VertexDirect);
    assert_eq!(
        viewer("--graphics medium").preferences.path(),
        VoxelPath::ComputeDirect
    );
    assert_eq!(
        viewer("view --graphics low").preferences.fallback(),
        VoxelFallback::Allow
    );
    let bench = viewer("lab --graphics medium --submission indirect --headless");
    assert_eq!(bench.preferences.path(), VoxelPath::ComputeIndirect);
    assert!(!bench.preferences.compacts_voxels());
    assert!(!bench.preferences.gpu_visibility());
    for command in ["view", "benchmark"] {
        let pilot = viewer(&format!(
            "{command} --graphics medium --submission gpu-indirect"
        ));
        assert!(pilot.preferences.gpu_visibility());
        assert_eq!(pilot.preferences.path(), VoxelPath::GpuIndirect);
        assert_eq!(pilot.requested, ("medium", "gpu-indirect"));
    }
    assert!(parse_from("animatrwr render shot soldier_agent_female --graphics medium --submission gpu-indirect -o agent.png".split_whitespace()).is_err());
    assert_eq!(
        bench.preferences.fallback(),
        VoxelFallback::RequireRequested
    );
    for command in [
        "view",
        "benchmark",
        "render shot soldier_agent_female -o agent.png",
    ] {
        for invalid in [
            "--submission indirect",
            "--graphics low --submission indirect",
            "--submission gpu-indirect",
            "--graphics low --submission gpu-indirect",
            "--graphics high --submission direct",
            "--graphics high --submission gpu-indirect",
        ] {
            let args = format!("animatrwr {command} {invalid}");
            assert!(parse_from(args.split_whitespace()).is_err());
        }
    }
    let Request::Render { preferences, .. } = parse_from(
        "animatrwr render sequence costume_panda --graphics medium -o seq".split_whitespace(),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(preferences.path(), VoxelPath::ComputeDirect);
    assert_eq!(preferences.fallback(), VoxelFallback::RequireRequested);
    assert!(parse_from(["animatrwr", "packages", "list", "--graphics", "low"]).is_err());
}

#[test]
fn high_selects_compaction_with_the_hosts_fallback_policy() {
    use bevy_voxel_anim::{VoxelFallback, VoxelPath};
    for (args, fallback) in [
        ("", VoxelFallback::Allow),
        ("view", VoxelFallback::Allow),
        ("benchmark", VoxelFallback::RequireRequested),
        ("lab --headless", VoxelFallback::RequireRequested),
    ] {
        for (flags, submission) in [
            ("", "auto"),
            ("--submission auto", "auto"),
            ("--submission indirect", "indirect"),
        ] {
            let request = viewer(&format!("{args} --graphics high {flags}"));
            assert_eq!(request.requested, ("high", submission));
            let preferences = request.preferences;
            assert_eq!(preferences.path(), VoxelPath::ComputeIndirect);
            assert_eq!(preferences.fallback(), fallback);
            assert!(preferences.compacts_voxels());
            assert!(preferences.direct_capture());
            assert!(!preferences.gpu_visibility());
        }
    }
}

#[test]
fn automatic_photographs_prefer_high_and_allow_classic() {
    use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRenderPreferences};

    let reference = super::graphics::GraphicsArgs::default()
        .resolve_reference()
        .unwrap();
    assert_eq!(reference.path(), VoxelPath::VertexDirect);
    let directory = tempfile::tempdir().unwrap();
    for (command, name) in [
        ("shot costume_panda", "panda.png"),
        ("sequence costume_panda", "frames"),
        ("catalogue", "photos"),
    ] {
        let output = directory.path().join(name);
        for flags in ["", "--graphics auto", "--submission direct"] {
            let Request::Render {
                preferences, ultra, ..
            } = render(&format!("{command} {flags}"), &output).unwrap()
            else {
                panic!("expected a render request")
            };
            assert_eq!(preferences, VoxelRenderPreferences::compacted());
            assert!(!ultra);
        }
        let Request::Render { preferences, .. } =
            render(&format!("{command} --graphics low"), &output).unwrap()
        else {
            panic!("expected a render request")
        };
        assert_eq!(preferences.path(), VoxelPath::VertexDirect);
        assert_eq!(preferences.fallback(), VoxelFallback::RequireRequested);
        assert!(render(&format!("{command} --submission indirect"), &output).is_err());
    }
    assert_eq!(
        viewer("--graphics auto").preferences.path(),
        VoxelPath::VertexDirect
    );
    assert_eq!(
        viewer("benchmark").preferences.path(),
        VoxelPath::VertexDirect
    );
}

#[test]
fn standard_exports_require_automatic_submission_and_ignore_viewer_settings() {
    use bevy_voxel_anim::VoxelFallback;

    let directory = tempfile::tempdir().unwrap();
    for (command, name) in [
        ("shot costume_panda", "panda.png"),
        ("sequence costume_panda", "frames"),
        ("catalogue", "photos"),
    ] {
        let output = directory.path().join(name);
        for profile in ["high", "ultra"] {
            let args = format!("{command} --graphics {profile}");
            let error = render(&format!("{args} --submission indirect"), &output).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            let Request::Render {
                preferences, ultra, ..
            } = render(&args, &output).unwrap()
            else {
                panic!("expected a render request")
            };
            assert_eq!(preferences.fallback(), VoxelFallback::RequireRequested);
            assert_eq!(preferences.compacts_voxels(), profile == "high");
            assert_eq!(ultra, profile == "ultra");
        }
    }
}

#[test]
fn bare_and_explicit_view_have_the_same_defaults_and_options() {
    for prefix in ["", "view"] {
        let default = viewer(prefix);
        assert!(default.startup.is_none());
        assert!(default.package.package.is_none());
        assert!(default.package.animations_from.is_none());
        assert_eq!(default.rotation, RotationSettings::default());
        assert_eq!(default.language, None);
        assert_eq!(
            default.mode,
            ViewerMode::Interactive {
                window_size: None,
                show_rot_cycle: false,
                no_oit_fades: false,
                graphics: None,
                vsync: None,
                near_camera_fade: None,
            }
        );

        let selected = viewer(&format!(
            "{prefix} --window-size 800x600 --show-rot-cycle --language en-GB \
             -p game/vanilla.winter --animations-from game/vanilla \
             --rotation corrected-slerp --transport-range 145,170"
        ));
        assert_eq!(
            selected.package.package.as_deref(),
            Some("game/vanilla.winter")
        );
        assert_eq!(
            selected.package.animations_from.as_deref(),
            Some("game/vanilla")
        );
        assert_eq!(selected.rotation.method, RotationMethod::CorrectedSlerp);
        assert_eq!(selected.rotation.range.degrees(), (145., 170.));
        assert_eq!(selected.language, Some("en-GB".parse().unwrap()));
        assert_eq!(
            selected.mode,
            ViewerMode::Interactive {
                window_size: Some((800, 600)),
                show_rot_cycle: true,
                no_oit_fades: false,
                graphics: None,
                vsync: None,
                near_camera_fade: None,
            }
        );
    }
}

#[test]
fn ordered_fades_default_on_and_allow_a_session_opt_out() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("media/packages")).unwrap();
    let dir = root.path().join("animatrwr");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("settings.toml"), "[display]\ngraphics='ultra'\n").unwrap();
    for (args, disabled) in [
        ("", false),
        ("--no-oit-fades", true),
        ("view --graphics ultra --oit-pair", false),
        ("view --graphics high --oit-fades", false),
        ("view --graphics ultra", false),
        ("view --graphics high", false),
        ("view --graphics ultra --no-oit-fades", true),
        ("view --graphics high --no-oit-fades", true),
    ] {
        let mut request = viewer_with_root(args, || Some(root.path().into()));
        assert!(request.ultra || request.preferences.compacts_voxels());
        request.package.discovery.rwr_dir = Some(root.path().into());
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        crate::prepare_viewer(&mut app, &request).unwrap();
        assert_eq!(
            app.world()
                .contains_resource::<animatrwr::plugins::viewer::DisableOitFades>(),
            disabled,
            "{args}"
        );
    }
}

#[test]
fn ordered_fade_switches_are_exclusive_to_high_and_ultra_viewers() {
    for flag in ["--oit-fades", "--oit-pair", "--no-oit-fades"] {
        for args in [
            "view --graphics medium",
            "view --graphics low",
            "view --graphics auto",
            "benchmark --graphics ultra",
            "render shot costume_panda --graphics ultra -o panda.png",
        ] {
            assert!(parse_from(format!("animatrwr {args} {flag}").split_whitespace()).is_err());
        }
    }
    for flag in ["--oit-fades", "--oit-pair"] {
        let args = format!("animatrwr view --graphics high {flag} --no-oit-fades");
        let error = parse_from(args.split_whitespace()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
    }
}

#[test]
fn near_camera_fade_is_available_on_all_interactive_paths() {
    for mode in [
        "auto",
        "low",
        "medium",
        "medium --submission indirect",
        "medium --submission gpu-indirect",
        "high",
    ] {
        let request = viewer(&format!("view --near-camera-fade --graphics {mode}"));
        assert!(animatrwr::plugins::viewer::settings::supports_camera_fade(
            request.preferences
        ));
        assert!(matches!(
            request.mode,
            ViewerMode::Interactive {
                near_camera_fade: Some(true),
                ..
            }
        ));
    }
    for args in [
        "benchmark",
        "render shot soldier_cowboy_pink -a running -o shot.png",
    ] {
        assert!(
            parse_from(
                std::iter::once("animatrwr")
                    .chain(args.split_whitespace())
                    .chain(["--near-camera-fade"])
            )
            .is_err()
        );
    }
}

#[test]
fn fresh_viewer_fades_on_auto_without_creating_a_profile() {
    use bevy::window::{MonitorSelection, PresentMode, WindowMode};
    let root = tempfile::tempdir().unwrap();
    for args in ["", "view"] {
        let mut request = viewer_with_root(args, || Some(root.path().to_owned()));
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        let settings = app.world().resource::<ViewerSettings>();
        assert!(matches!(
            settings.source,
            SettingsSource::File { original: None, .. }
        ));
        let session = app.world().resource::<ViewerPreferences>();
        assert_eq!(*session, settings.defaults);
        assert!(session.near_camera_fade);
        let window = crate::viewer_window(request.mode, session.vsync);
        assert_eq!(
            window.mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        );
        assert_eq!(window.present_mode, PresentMode::Fifo);
        assert_eq!(
            request.preferences.path(),
            bevy_voxel_anim::VoxelPath::VertexDirect
        );
        assert!(request.startup.is_none());
    }
    assert!(!root.path().join("animatrwr").exists());
}

#[test]
fn settings_lookup_is_interactive_and_optional() {
    for args in [
        "packages list",
        "packages check game/vanilla",
        "packages check-all",
    ] {
        let command = std::iter::once("animatrwr").chain(args.split_whitespace());
        let request =
            super::parse_with_root(command, || panic!("unexpected lookup for {args}")).unwrap();
        assert!(matches!(request, Request::Packages(..)));
    }
    for args in [
        "benchmark",
        "lab",
        "bench --headless",
        "--no-settings",
        "view --no-settings --vsync=false",
    ] {
        let mut request = viewer_with_root(args, || panic!("unexpected preferences lookup"));
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        if let ViewerMode::Interactive { .. } = request.mode {
            let settings = app.world().resource::<ViewerSettings>();
            assert!(matches!(settings.source, SettingsSource::Disabled));
            assert_eq!(settings.saved, settings.defaults);
            assert_eq!(
                app.world().resource::<ViewerPreferences>().vsync,
                !args.contains("vsync=false")
            );
        } else {
            assert!(!app.world().contains_resource::<ViewerSettings>());
            assert!(!app.world().contains_resource::<ViewerPreferences>());
        }
    }
    for args in [
        "--no-settings lab",
        "benchmark --no-settings",
        "lab --vsync",
        "packages list --no-settings",
        "render catalogue --no-settings -o output",
        "view --vsync=nope",
        "view --near-camera-fade --near-camera-fade=false",
    ] {
        assert!(
            parse_from(std::iter::once("animatrwr").chain(args.split_whitespace())).is_err(),
            "{args}"
        );
    }
}

#[test]
fn explicit_auto_and_false_remain_distinct_from_omitted_flags() {
    for prefix in ["", "view"] {
        let explicit = viewer(&format!(
            "{prefix} --graphics auto --near-camera-fade=false --vsync=false"
        ));
        let implicit = viewer(prefix);
        assert_eq!(explicit.preferences, implicit.preferences);
        assert!(matches!(
            explicit.mode,
            ViewerMode::Interactive {
                graphics: Some(animatrwr::plugins::viewer::settings::GraphicsProfile::Auto),
                near_camera_fade: Some(false),
                vsync: Some(false),
                ..
            }
        ));
        assert!(matches!(
            implicit.mode,
            ViewerMode::Interactive {
                graphics: None,
                near_camera_fade: None,
                vsync: None,
                ..
            }
        ));
    }
}

#[test]
fn session_overrides_never_replace_saved_intent() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("animatrwr");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("settings.toml");
    let original =
        "[display]\nvsync=false\n[camera]\nnear_camera_fade=true\nfade_range=[10.0, 22.0]\n";
    std::fs::write(&file, original).unwrap();
    for (args, vsync, fade) in [
        ("", false, true),
        ("--graphics medium", false, true),
        ("view --graphics high --vsync", true, true),
        ("view --graphics low", false, true),
        (
            "view --graphics medium --submission gpu-indirect",
            false,
            true,
        ),
        (
            "view --graphics high --vsync=true --near-camera-fade=false",
            true,
            false,
        ),
    ] {
        let mut request = viewer_with_root(args, || Some(temp.path().to_owned()));
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        let settings = app.world().resource::<ViewerSettings>();
        assert!(settings.saved.near_camera_fade);
        assert!(!settings.saved.vsync);
        let session = app.world().resource::<ViewerPreferences>();
        assert_eq!(
            (session.vsync, session.near_camera_fade),
            (vsync, fade),
            "{args}"
        );
        assert_eq!(session.fade_range.distances(), [10., 22.]);
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), original);
}

#[test]
fn old_profiles_keep_explicit_opt_out_and_inherit_commented_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("animatrwr");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("settings.toml");
    for (prefix, args, enabled) in [
        ("# ", "view", true),
        ("", "view", false),
        ("", "view --near-camera-fade", true),
        ("# ", "view --near-camera-fade=false", false),
    ] {
        let text = format!(
            "schema_version = 1\n[camera]\n{prefix}near_camera_fade = false\nfade_range = [10, 22]\n"
        );
        std::fs::write(&file, &text).unwrap();
        let mut request = viewer_with_root(args, || Some(temp.path().into()));
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        let session = app.world().resource::<ViewerPreferences>();
        assert_eq!(session.near_camera_fade, enabled);
        assert_eq!(session.fade_range.distances(), [10., 22.]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[test]
fn saved_display_is_resolved_before_submission_validation_and_window_creation() {
    use animatrwr::plugins::viewer::settings::{Edit, GraphicsProfile, SettingsEdits};
    use bevy::prelude::UVec2;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("animatrwr");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("settings.toml");
    std::fs::write(
        &file,
        "[display]\nfullscreen=false\nwindow_size=[910,630]\ngraphics='medium'\n",
    )
    .unwrap();
    let open = |args| {
        let mut request = viewer_with_root(args, || Some(root.path().into()));
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        (app, request)
    };
    let (mut app, request) = open("view --submission indirect --near-camera-fade");
    assert_eq!(request.requested, ("medium", "indirect"));
    assert_eq!(
        crate::viewer_window(request.mode, true).physical_size(),
        UVec2::new(910, 630)
    );
    app.world_mut()
        .resource_mut::<ViewerSettings>()
        .apply(SettingsEdits {
            graphics: Edit::Set(GraphicsProfile::High),
            ..Default::default()
        })
        .unwrap();
    let (_, restarted) = open("");
    assert!(restarted.preferences.compacts_voxels());
    let (app, forced) = open("--graphics auto --window-size 800x600");
    assert_eq!(forced.requested.0, "auto");
    assert_eq!(
        crate::viewer_window(forced.mode, true).physical_size(),
        UVec2::new(800, 600)
    );
    assert_eq!(
        app.world().resource::<ViewerSettings>().saved.graphics,
        GraphicsProfile::High
    );
    assert!(
        super::parse_with_root(["animatrwr", "view", "--submission", "direct"], || Some(
            root.path().into()
        ))
        .is_err()
    );
    let original = "[display]\ngraphics='ultra' # keep\n";
    std::fs::write(&file, original).unwrap();
    for profile in [
        GraphicsProfile::Auto,
        GraphicsProfile::Low,
        GraphicsProfile::Medium,
        GraphicsProfile::High,
    ] {
        let args = format!("view --graphics {}", profile.key());
        let mut forced = viewer_with_root(&args, || Some(root.path().into()));
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut forced);
        assert!(!forced.ultra);
        assert_eq!(
            app.world().resource::<ViewerPreferences>().graphics,
            profile
        );
        assert_eq!(
            app.world().resource::<ViewerSettings>().saved.graphics,
            GraphicsProfile::Ultra
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    }
    let (mut app, request) = open("view");
    assert!(request.ultra);
    assert_eq!(request.requested, ("ultra", "auto"));
    assert_eq!(
        app.world().resource::<ViewerPreferences>().graphics,
        GraphicsProfile::Ultra
    );
    app.world_mut()
        .resource_mut::<ViewerSettings>()
        .apply(SettingsEdits {
            vsync: Edit::Set(false),
            ..Default::default()
        })
        .unwrap();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("graphics='ultra' # keep")
    );
    let (_, request) = open("--no-settings");
    assert_eq!(request.requested.0, "auto");
}

#[test]
fn apply_saves_only_deliberate_edits_during_a_cli_override() {
    use animatrwr::plugins::viewer::settings::{Edit, SettingsEdits, ViewerOverrides};
    let temp = tempfile::tempdir().unwrap();
    let start = |args| {
        let mut app = App::new();
        let mut request = viewer_with_root(args, || Some(temp.path().into()));
        crate::configure_settings(&mut app, &mut request);
        app
    };
    let mut app =
        start("--vsync=false --language en-GB --graphics medium --near-camera-fade=false");
    assert!(!app.world().resource::<ViewerPreferences>().vsync);
    let launch = app.world().resource::<ViewerOverrides>();
    assert_eq!(launch.vsync, Some(false));
    assert_eq!(launch.language, Some("en-GB".parse().unwrap()));
    assert_eq!(launch.near_camera_fade, Some(false));
    app.world_mut()
        .resource_mut::<ViewerSettings>()
        .apply(SettingsEdits {
            fade_range: Edit::Set(bevy_voxel_anim::VoxelCameraFadeRange::new(12., 28.).unwrap()),
            ..SettingsEdits::default()
        })
        .unwrap();
    let restarted = start("");
    let saved = restarted.world().resource::<ViewerPreferences>();
    assert!(saved.vsync);
    assert_eq!(saved.language, None);
    assert!(saved.near_camera_fade);
    assert_eq!(saved.fade_range.distances(), [12., 28.]);
}

#[test]
fn viewer_only_overrides_model_fades_for_an_explicit_range() {
    use bevy::prelude::{IsDefaultUiCamera, PostStartup};
    use bevy_voxel_anim::{VoxelCameraFade, VoxelCameraFadeRange};

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("animatrwr");
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir_all(temp.path().join("media/packages")).unwrap();
    for (setting, fixed) in [("", false), ("fade_range = [15, 30]", true)] {
        std::fs::write(dir.join("settings.toml"), format!("[camera]\n{setting}\n")).unwrap();
        let mut request = viewer_with_root("view", || Some(temp.path().into()));
        request.package.discovery.rwr_dir = Some(temp.path().into());
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        crate::prepare_viewer(&mut app, &request).unwrap();
        let camera = app.world_mut().spawn(IsDefaultUiCamera).id();
        app.world_mut().run_schedule(PostStartup);
        assert!(app.world().get::<VoxelCameraFade>(camera).is_some());
        assert_eq!(
            app.world().get::<VoxelCameraFadeRange>(camera).copied(),
            fixed.then(VoxelCameraFadeRange::default)
        );
    }
}

#[test]
fn viewer_receives_preferred_language_and_per_camera_range() {
    use bevy::prelude::{IsDefaultUiCamera, PostStartup};
    use bevy_voxel_anim::{VoxelCameraFade, VoxelCameraFadeRange};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("animatrwr");
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir_all(temp.path().join("media/packages")).unwrap();
    for (args, saved) in [
        ("view", "en-GB"),
        ("view --graphics low", "en-GB"),
        ("view --graphics medium --submission gpu-indirect", "en-GB"),
        ("view --graphics ultra", "en-GB"),
        ("--graphics medium --near-camera-fade", "en-GB"),
        (
            "view --graphics high --near-camera-fade --language en-GB",
            "system",
        ),
    ] {
        std::fs::write(
            dir.join("settings.toml"),
            format!("[camera]\nfade_range=[12,28]\n[interface]\nlanguage='{saved}'\n"),
        )
        .unwrap();
        let mut request = viewer_with_root(args, || Some(temp.path().into()));
        request.package.discovery.rwr_dir = Some(temp.path().into());
        let mut app = App::new();
        crate::configure_settings(&mut app, &mut request);
        crate::prepare_viewer(&mut app, &request).unwrap();
        let camera = app.world_mut().spawn(IsDefaultUiCamera).id();
        app.world_mut().run_schedule(PostStartup);
        let world = app.world();
        assert_eq!(
            world.resource::<ViewerLanguage>(),
            &"en-GB".parse::<ViewerLanguage>().unwrap()
        );
        assert_eq!(
            world.resource::<ViewerSettings>().saved.language,
            (saved != "system").then(|| saved.parse().unwrap())
        );
        assert!(world.get::<VoxelCameraFade>(camera).is_some());
        assert_eq!(
            world
                .get::<VoxelCameraFadeRange>(camera)
                .unwrap()
                .distances(),
            [12., 28.]
        );
    }
}

#[test]
fn viewer_startup_overrides_are_independent() {
    for (args, model, clip, paused, time) in [
        ("view costume_panda", Some("costume_panda"), None, false, 0.),
        ("view -a running", None, Some("running"), false, 0.),
        ("view --paused", None, None, true, 0.),
        ("view --time 0", None, None, false, 0.),
        ("view -t 0.35", None, None, false, 0.35),
        ("--paused -a 2", None, Some("2"), true, 0.),
        (
            "view nested/test.xml -a running --paused --time 0.35",
            Some("nested/test.xml"),
            Some("running"),
            true,
            0.35,
        ),
    ] {
        assert_eq!(
            viewer(args).startup,
            Some(ViewerStartup {
                model: model.map(str::to_owned),
                animation: clip.map(str::to_owned),
                time,
                paused
            }),
            "{args}"
        );
    }
    let request = parse_from(["animatrwr", "view", "my model", "-a", "dancing, flossing"]).unwrap();
    let Request::Viewer(view) = request else {
        panic!("expected viewer")
    };
    let startup = view.startup.unwrap();
    assert_eq!(startup.model.as_deref(), Some("my model"));
    assert_eq!(startup.animation.as_deref(), Some("dancing, flossing"));
    for args in [
        "view --time=-0.5",
        "view -t NaN",
        "view --time inf",
        "view a b",
        "benchmark --paused",
        "--paused bench",
        "lab -a running",
        "-t 0 render catalogue -o dir",
    ] {
        let error =
            parse_from(std::iter::once("animatrwr").chain(args.split_whitespace())).unwrap_err();
        assert_eq!(error.exit_code(), 2, "{args}");
    }
}

#[test]
fn only_automatic_viewing_can_use_the_embedded_character() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("media/packages")).unwrap();
    for (args, fallback) in [
        ("", true),
        ("view --show-rot-cycle --language en-GB", true),
        ("view -p game/vanilla", false),
        ("bench", false),
    ] {
        let mut request = viewer(args);
        request.package.discovery.rwr_dir = Some(dir.path().into());
        let mut app = App::new();
        let result = crate::prepare_viewer(&mut app, &request);
        if fallback {
            result.unwrap();
            assert_eq!(
                app.world().contains_resource::<ShowRotationCycle>(),
                args.contains("--show-rot-cycle")
            );
            assert_eq!(
                app.world().get_resource::<ViewerLanguage>(),
                request.language.as_ref()
            );
            assert_eq!(
                app.world().resource::<RotationSettings>(),
                &request.rotation
            );
        } else {
            assert!(
                matches!(result, Err(rwr_catalog::SelectionError::PackageNotFound(key)) if key == "game/vanilla")
            );
        }
    }
}

#[test]
fn viewer_shorthand_never_leaks_into_another_command() {
    for args in [
        "--window-size 800x600 bench",
        "benchmark --window-size 800x600",
        "bench --headless --window-size 800x600",
        "--headless",
        "view --headless",
        "packages list --headless",
        "render catalogue --headless -o portraits",
        "lab --show-rot-cycle",
        "--show-rot-cycle render catalogue -o portraits",
        "--language en-GB packages list",
        "--rotation local-transport benchmark",
        "--transport-range 150,175 packages check-all",
        "-p game/vanilla render shot panda -o panda.png",
        "view --preset standard",
        "view --size 800x600",
        "view --camera top",
        "view --skeleton overlay",
        "view --animations-from vanilla",
        "bench --animations-from vanilla",
        "benchmark --skeleton only",
        "bench --skeleton only",
        "lab --skeleton only",
        "benchmark --joint-markers",
        "rendr",
        "costume_panda",
    ] {
        let error =
            CommandLine::parse_args(std::iter::once("animatrwr").chain(args.split_whitespace()))
                .unwrap_err();
        assert_eq!(error.exit_code(), 2, "{args}: {error}");
        if args.contains("--window-size") {
            assert!(error.to_string().contains("view --window-size"), "{error}");
        }
        if args == "rendr" {
            assert!(error.to_string().contains("render"), "{error}");
        }
    }
}

#[test]
fn root_help_points_to_view_and_lists_benchmark_aliases() {
    let help = CommandLine::parse_args(["animatrwr", "--help"])
        .unwrap_err()
        .to_string();
    assert!(
        help.contains("view --help") && help.contains("bench, lab"),
        "{help}"
    );
    assert!(!help.contains("--rotation"), "{help}");
    let view = CommandLine::parse_args(["animatrwr", "view", "--help"])
        .unwrap_err()
        .to_string();
    assert!(
        view.contains("--window-size") && view.contains("--rotation"),
        "{view}"
    );
}

#[test]
fn all_benchmark_spellings_configure_the_same_timed_viewer() {
    for command in ["benchmark", "bench", "lab"] {
        let default = viewer(command);
        assert_eq!(
            default.mode,
            ViewerMode::Benchmark {
                headless: false,
                preset: BenchmarkPreset::Quick,
                partial_grid: false,
                sticks: false,
            }
        );
        assert_eq!(default.rotation, RotationSettings::default());
        let selected = viewer(&format!(
            "{command} --headless --preset standard --grid partial --skeleton overlay \
             --language en-GB --package winter --animations-from vanilla --rotation shortest-arc"
        ));
        assert_eq!(selected.language, Some("en-GB".parse().unwrap()));
        assert_eq!(selected.package.package.as_deref(), Some("winter"));
        assert_eq!(selected.package.animations_from.as_deref(), Some("vanilla"));
        assert_eq!(selected.rotation.method, RotationMethod::ShortestArc);
        assert_eq!(
            selected.mode,
            ViewerMode::Benchmark {
                headless: true,
                preset: BenchmarkPreset::Standard,
                partial_grid: true,
                sticks: true,
            }
        );
    }
}

#[test]
fn grid_and_sticks_are_independent_of_the_preset() {
    for (args, preset, partial, sticks) in [
        ("bench --grid partial", BenchmarkPreset::Quick, true, false),
        (
            "lab --preset standard --skeleton overlay",
            BenchmarkPreset::Standard,
            false,
            true,
        ),
    ] {
        let request = viewer(args);
        let window = crate::viewer_window(request.mode, true);
        assert_eq!(window.physical_size(), bevy::math::UVec2::new(800, 600));
        assert_eq!(window.present_mode, bevy::window::PresentMode::AutoNoVsync);
        assert!(!window.resizable);

        let mut app = App::new();
        app.init_resource::<AnimationViewer>();
        crate::add_benchmark(&mut app, request.mode);
        assert!(app.is_plugin_added::<LabBenchPlugin>());
        assert_eq!(app.world().resource::<BenchmarkPreset>(), &preset);
        assert_eq!(app.world().contains_resource::<PartialGrid>(), partial);
        assert_eq!(
            app.world().resource::<AnimationViewer>().show_sticks,
            sticks
        );
    }
}

#[test]
fn discovery_options_reach_every_leaf() {
    for command in [
        "view",
        "benchmark",
        "packages list",
        "packages check",
        "packages check-all",
        "render shot",
        "render sequence",
        "render catalogue",
    ] {
        let args = std::iter::once("animatrwr")
            .chain(command.split_whitespace())
            .chain(["--help"]);
        let help = CommandLine::parse_args(args).unwrap_err();
        assert_eq!(help.kind(), ErrorKind::DisplayHelp, "{command}");
        for flag in ["--rwr-dir", "--workshop-dir", "--asset-root"] {
            assert!(help.to_string().contains(flag), "{command} missing {flag}");
        }
    }
}

#[test]
fn discovery_keeps_every_root_in_command_line_order() {
    let (roots, cli) = CommandLine::parse_args([
        "animatrwr",
        "--workshop-dir",
        "one",
        "--asset-root",
        "a=First = root",
        "render",
        "--asset-root=b=second",
        "--workshop-dir",
        "two",
        "sequence",
        "panda",
        "--rwr-dir",
        "Running With Rifles",
        "--workshop-dir",
        "three",
        "--asset-root",
        "c=third",
        "-o",
        "frames",
    ])
    .unwrap();
    assert!(matches!(cli, Command::Render(Render::Sequence { .. })));
    assert_eq!(roots.rwr_dir, Some(PathBuf::from("Running With Rifles")));
    assert_eq!(
        roots.workshop_dirs,
        ["one", "two", "three"].map(PathBuf::from)
    );
    assert_eq!(
        roots.asset_roots,
        [
            ("a".into(), "First = root".into()),
            ("b".into(), "second".into()),
            ("c".into(), "third".into()),
        ]
    );
}

#[test]
fn a_second_installation_cannot_silently_replace_the_first() {
    let error = CommandLine::parse_args([
        "animatrwr",
        "--rwr-dir",
        "first",
        "packages",
        "list",
        "--rwr-dir",
        "second",
    ])
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
    assert!(error.to_string().contains("--rwr-dir"));
}

#[test]
fn package_check_takes_a_key_without_a_character_selection() {
    let (roots, cli) = CommandLine::parse_args([
        "animatrwr",
        "--rwr-dir",
        "game",
        "packages",
        "check",
        "winter",
        "--animations-from",
        "vanilla",
    ])
    .unwrap();
    assert_eq!(roots.rwr_dir, Some(PathBuf::from("game")));
    assert!(
        matches!(cli, Command::Packages(Packages::Check {key, animations_from:Some(library)})
        if key == "winter" && library == "vanilla")
    );
}

#[test]
fn package_help_distinguishes_tasks_and_points_to_keys() {
    let bare = CommandLine::parse_args(["animatrwr", "packages"]).unwrap_err();
    assert_eq!(bare.exit_code(), 2);
    let help = CommandLine::parse_args(["animatrwr", "packages", "--help"]).unwrap_err();
    assert_eq!(help.exit_code(), 0);
    for message in [bare.to_string(), help.to_string()] {
        for task in ["list", "check", "check-all"] {
            assert!(message.contains(task), "{message}");
        }
    }
    let missing = CommandLine::parse_args(["animatrwr", "packages", "check"]).unwrap_err();
    assert_eq!(missing.kind(), ErrorKind::MissingRequiredArgument);
    assert!(missing.to_string().contains("<KEY>"), "{missing}");
    assert!(
        missing.to_string().contains("animatrwr packages list"),
        "{missing}"
    );
}

#[test]
fn package_tasks_reject_unrelated_options_before_discovery() {
    for args in [
        "list vanilla",
        "list --animations-from vanilla",
        "list --package vanilla",
        "list --language en-GB",
        "check --package vanilla",
        "check --animations-from vanilla",
        "check vanilla --rotation shortest-arc",
        "check vanilla --window-size 800x600",
        "check vanilla --preset quick",
        "check-all vanilla",
        "check-all --animations-from vanilla",
        "check-all -p vanilla",
    ] {
        let error = CommandLine::parse_args(
            ["animatrwr", "packages"]
                .into_iter()
                .chain(args.split_whitespace()),
        )
        .unwrap_err();
        assert_eq!(error.exit_code(), 2, "{args}: {error}");
    }
}

#[test]
fn package_tasks_resolve_repeated_roots_and_report_ambiguous_names() {
    use crate::packages::{PackageError, run};
    use rwr_catalog::SelectionError;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("media/packages")).unwrap();
    let first = root.join("First = root");
    let second = root.join("Second");
    for path in [&first, &second] {
        std::fs::create_dir_all(path.join("mod/models")).unwrap();
    }
    let first = format!("a={}", first.display());
    let second = format!("b={}", second.display());
    let execute = |task: &[&str]| {
        let args = [
            "animatrwr",
            "--rwr-dir",
            root.to_str().unwrap(),
            "--asset-root",
            &first,
            "packages",
        ];
        let (roots, command) = CommandLine::parse_args(
            args.into_iter()
                .chain(task.iter().copied())
                .chain(["--asset-root", &second]),
        )
        .unwrap();
        let Command::Packages(command) = command else {
            panic!("expected a package command")
        };
        run(&roots, command)
    };
    execute(&["list"]).unwrap();
    execute(&["check-all"]).unwrap();
    for task in [
        &["check", "mod"][..],
        &["check", "a/mod", "--animations-from", "mod"],
    ] {
        let error = execute(task).unwrap_err();
        assert!(
            matches!(&error, PackageError::Selection(SelectionError::AmbiguousPackage {
            selector, candidates,
        }) if selector == "mod" && candidates.len() == 2)
        );
        let message = error.to_string();
        assert!(
            message.contains("a/mod") && message.contains("b/mod"),
            "{message}"
        );
    }
    assert!(
        matches!(execute(&["check", "b/mod"]), Err(PackageError::NoCharacters(key)) if key.as_str() == "b/mod")
    );
    assert!(
        matches!(execute(&["check", "missing"]), Err(PackageError::Selection(SelectionError::PackageNotFound(key))) if key == "missing")
    );
}

#[test]
fn shared_character_and_camera_values_survive_nested_parsing() {
    let cli = parse_from([
        "animatrwr",
        "render",
        "shot",
        "panda",
        "-p",
        "winter",
        "--animations-from",
        "vanilla",
        "--rotation",
        "corrected-slerp",
        "--transport-range",
        "145,171.5",
        "--yaw",
        "-45",
        "--pitch",
        "-15",
        "--roll",
        "-5",
        "--target",
        "-1,30,-2",
        "-o",
        "my shots/pose.png",
        "--overwrite",
    ])
    .unwrap();
    let Request::Render {
        photo,
        package,
        rotation,
        ..
    } = cli
    else {
        panic!("expected a single photograph");
    };
    assert_eq!(photo.model.as_deref(), Some("panda"));
    assert_eq!(photo.output, PathBuf::from("my shots/pose.png"));
    assert_eq!(package.package.as_deref(), Some("winter"));
    assert_eq!(package.animations_from.as_deref(), Some("vanilla"));
    assert_eq!(rotation.method, RotationMethod::CorrectedSlerp);
    assert_eq!(rotation.range.degrees(), (145., 171.5));
    assert_eq!((photo.yaw, photo.pitch, photo.roll), (-45., -15., -5.));
    assert_eq!(photo.target, Some([-1., 30., -2.]));
}

#[test]
fn invalid_values_fail_before_dispatch() {
    for args in [
        "view --window-size 0x600",
        "benchmark --transport-range 175,150",
        "benchmark --rotation unknown",
        "packages --asset-root =empty list",
        "packages check vanilla --asset-root missing=",
        "render shot test --target -1,NaN,0 -o pic.png",
        "render shot test --yaw invalid -o pic.png",
    ] {
        let error =
            CommandLine::parse_args(std::iter::once("animatrwr").chain(args.split_whitespace()))
                .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ValueValidation, "{args}: {error}");
    }
    let error = CommandLine::parse_args(["animatrwr", "packages", "check", " "]).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ValueValidation);
}

#[cfg(any(unix, windows))]
#[test]
fn paths_do_not_require_unicode() {
    #[cfg(windows)]
    let path = <OsString as std::os::windows::ffi::OsStringExt>::from_wide(&[0xd800]);
    #[cfg(unix)]
    let path = <OsString as std::os::unix::ffi::OsStringExt>::from_vec(vec![0xff]);
    let mut named = OsString::from("alias=");
    named.push(&path);
    let (roots, cli) = CommandLine::parse_args([
        "animatrwr".into(),
        "--rwr-dir".into(),
        path.clone(),
        "render".into(),
        "--asset-root".into(),
        named,
        "catalogue".into(),
        "--workshop-dir".into(),
        path.clone(),
        "-o".into(),
        path.clone(),
    ])
    .unwrap();
    let path = PathBuf::from(path);
    assert_eq!(roots.rwr_dir.as_ref(), Some(&path));
    assert_eq!(roots.workshop_dirs, std::slice::from_ref(&path));
    assert_eq!(roots.asset_roots, [("alias".into(), path.clone())]);
    assert!(matches!(cli, Command::Render(Render::Catalogue { output, .. }) if output == path));
}

#[test]
fn viewer_language_and_shared_numeric_constraints() {
    assert_eq!(
        viewer("--language EN_gb").language,
        viewer("bench --language en-US").language
    );
    let error = parse_from(["animatrwr", "--language", "fr"])
        .unwrap_err()
        .to_string();
    assert!(error.contains("available languages") && error.contains("en-GB"));
    for size in [
        "",
        "0x720",
        "800x0",
        "1x4294967296",
        "800",
        "3x4x5",
        "x64",
        "ax2",
        "3x-1",
    ] {
        assert!(
            parse_from(["animatrwr", "--window-size", size]).is_err(),
            "{size}"
        );
        assert!(
            parse_from([
                "animatrwr",
                "render",
                "catalogue",
                "--size",
                size,
                "-o",
                "frames"
            ])
            .is_err(),
            "{size}"
        );
    }
    for range in [
        "0,0", "0,181", "175,150", "-1,90", "90", "1,2,3", "NaN,175", "120,inf",
    ] {
        assert!(
            parse_from(["animatrwr", &format!("--transport-range={range}")]).is_err(),
            "{range}"
        );
    }
}

fn render(task: &str, output: &std::path::Path) -> clap::error::Result<Request> {
    let args = ["animatrwr", "render"]
        .into_iter()
        .chain(task.split_whitespace())
        .map(OsString::from);
    super::parse_with_root(
        args.chain(["-o".into(), output.as_os_str().to_owned()]),
        || panic!("unexpected preferences lookup for render {task}"),
    )
}

#[test]
fn glow_is_opt_in_for_voxel_photographs() {
    let dir = tempfile::tempdir().unwrap();
    for task in ["shot agent", "sequence agent", "catalogue"] {
        let out = dir.path().join(if task.starts_with("shot") {
            "a.png"
        } else {
            "frames"
        });
        for args in [
            "",
            "--glow",
            "--glow --graphics high",
            "--glow --graphics ultra --skeleton overlay",
        ] {
            let Request::Render { photo, .. } = render(&format!("{task} {args}"), &out).unwrap()
            else {
                panic!("expected render");
            };
            assert_eq!(photo.glow, !args.is_empty());
        }
        for conflict in ["--graphics low", "--graphics medium", "--skeleton only"] {
            assert!(
                matches!(render(&format!("{task} --glow {conflict}"), &out), Err(e) if e.kind() == ErrorKind::ArgumentConflict)
            );
        }
    }
}

#[test]
fn camera_presets_supply_only_the_omitted_angles() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shot.png");
    for (options, expected) in [
        ("", (0., 0., 0.)),
        ("--camera front", (0., 0., 0.)),
        ("--camera back", (180., 0., 0.)),
        ("--camera left", (90., 0., 0.)),
        ("--camera right", (-90., 0., 0.)),
        ("--camera top", (0., 90., 0.)),
        ("--camera oblique", (45., 35.264, 0.)),
        ("--camera oblique --pitch 0", (45., 0., 0.)),
        ("--pitch 0 --camera oblique", (45., 0., 0.)),
        ("--yaw 0 --camera oblique --roll -10", (0., 35.264, -10.)),
        ("--pitch -30 --camera top --yaw 15", (15., -30., 0.)),
    ] {
        let Request::Render { photo, .. } =
            render(&format!("shot agent {options}"), &file).unwrap()
        else {
            panic!("expected a render request")
        };
        assert_eq!((photo.yaw, photo.pitch, photo.roll), expected, "{options}");
    }
}

#[test]
fn all_render_tasks_share_camera_and_output_size() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shot.png");
    for (task, output, size, expected) in [
        ("shot agent", file.as_path(), "-s 480x640", (480, 640)),
        ("sequence agent", dir.path(), "--size 640X480", (640, 480)),
        ("catalogue", dir.path(), "--size 320x320", (320, 320)),
    ] {
        let args = format!(
            "{task} {size} --camera oblique --yaw -15 --roll 2 --target -1,30,-2 --distance 110 --fov 30 --zoom 1.5 --padding 8"
        );
        let Request::Render { photo, .. } = render(&args, output).unwrap() else {
            panic!("expected a render request")
        };
        assert_eq!((photo.width, photo.height), expected);
        assert_eq!((photo.yaw, photo.pitch, photo.roll), (-15., 35.264, 2.));
        assert_eq!(
            (photo.target, photo.distance),
            (Some([-1., 30., -2.]), Some(110.))
        );
        assert_eq!((photo.fov, photo.zoom, photo.padding), (30., 1.5, 8.));
    }
}

#[test]
fn render_tasks_preserve_sampling_defaults_and_skeletons() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shot.PNG");
    let Request::Render {
        photo, rotation, ..
    } = render("shot agent", &file).unwrap()
    else {
        panic!("expected a render request")
    };
    assert_eq!(rotation, RotationSettings::default());
    assert_eq!(photo.animation, "still");
    assert_eq!(photo.sampling, Sampling::Pose(0.));
    assert_eq!(photo.skeleton, SkeletonMode::Disabled);
    assert!(!photo.joint_markers && !photo.overwrite);
    assert_eq!((photo.width, photo.height), (1024, 1024));
    assert_eq!((photo.fov, photo.zoom), (45., 1.));
    assert_eq!((photo.distance, photo.target), (None, None));
    for (task, model, sampling) in [
        ("shot agent -t 0.35", Some("agent"), Sampling::Pose(0.35)),
        ("catalogue --time 1", None, Sampling::Pose(1.)),
        (
            "sequence agent",
            Some("agent"),
            Sampling::Sequence { fps: None },
        ),
        (
            "sequence agent --fps 29.97",
            Some("agent"),
            Sampling::Sequence { fps: Some(29.97) },
        ),
    ] {
        let output = if task.starts_with("shot") {
            file.as_path()
        } else {
            dir.path()
        };
        for (option, expected) in [
            ("overlay", SkeletonMode::Overlay),
            ("only", SkeletonMode::Only),
        ] {
            let args = format!("{task} -a running --joint-markers --skeleton {option}");
            let Request::Render { photo, .. } = render(&args, output).unwrap() else {
                panic!("expected a render request")
            };
            assert_eq!(photo.model.as_deref(), model);
            assert_eq!(photo.animation, "running");
            assert_eq!(photo.sampling, sampling);
            assert_eq!(photo.skeleton, expected);
            assert!(photo.joint_markers);
        }
    }
}

#[test]
fn invalid_render_inputs_are_usage_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.png");
    for task in [
        "shot",
        "shot agent --fps 30",
        "sequence agent --time 0",
        "catalogue agent",
        "catalogue --fps 30",
        "sequence agent --fps NaN",
        "sequence agent --fps 0",
        "shot agent --size 0x600",
        "shot agent -s 800x0",
        "shot agent --window-size 800x600",
        "shot agent --camera isometric",
        "shot agent --camera left --camera right",
        "shot agent --yaw NaN",
        "shot agent --roll inf",
        "shot agent --pitch NaN",
        "shot agent --time NaN",
        "catalogue --time=-1",
        "shot agent --zoom 0",
        "shot agent --distance inf",
        "shot agent --distance 0",
        "shot agent --fov 180",
        "shot agent --fov 0",
        "shot agent --padding 50",
        "shot agent --joint-markers",
        "catalogue --skeleton off --joint-markers",
        "sequence agent --show-rot-cycle",
        "shot agent --language en-GB",
        "shot agent --skeleton overlay --skeleton only",
    ] {
        assert_eq!(render(task, &path).unwrap_err().exit_code(), 2, "{task}");
    }
    assert!(!path.exists());
}

#[test]
fn render_output_validation_never_creates_or_replaces_files() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("shot.png");
    std::fs::write(&existing, b"keep").unwrap();
    let folder = dir.path().join("frames.png");
    std::fs::create_dir(&folder).unwrap();
    assert!(render("shot agent", &existing).is_err());
    render("shot agent --overwrite", &existing).unwrap();
    assert!(render("shot agent --overwrite", &folder).is_err());
    assert!(render("shot agent", &dir.path().join("shot.jpg")).is_err());
    assert!(render("shot agent", &existing.join("child.png")).is_err());
    for task in ["catalogue", "sequence agent --overwrite"] {
        assert!(render(task, &existing).is_err());
        render(task, &folder.join("new")).unwrap();
    }
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
    assert!(!folder.join("new").exists());
}

#[test]
fn ultra_is_a_camera_request_independent_of_billboard_submission() {
    for profile in ["auto", "low", "medium", "high"] {
        assert!(!viewer(&format!("view --graphics {profile}")).ultra);
    }
    for args in [
        "view --graphics ultra",
        "view --graphics ultra --submission auto",
        "view --graphics ultra --near-camera-fade",
        "benchmark --graphics ultra",
        "benchmark --headless --graphics ultra",
    ] {
        let request = viewer(args);
        assert!(request.ultra);
        assert_eq!(request.requested, ("ultra", "auto"));
        assert_eq!(
            request.preferences.path(),
            bevy_voxel_anim::VoxelPath::ComputeDirect
        );
        assert!(!request.preferences.compacts_voxels());
        if args.starts_with("benchmark") {
            assert_eq!(
                request.preferences.fallback(),
                bevy_voxel_anim::VoxelFallback::RequireRequested
            );
        }
    }
    for args in [
        "view --submission direct",
        "view --submission indirect",
        "view --submission gpu-indirect",
        "benchmark --submission direct",
        "benchmark --headless --submission indirect",
        "benchmark --compact-voxels",
        "benchmark --submission gpu-indirect",
        "render shot soldier_agent_female -o a.png --submission direct",
        "render sequence soldier_agent_female -o seq --submission indirect",
        "render catalogue -o portraits --submission gpu-indirect",
        "packages list",
    ] {
        assert!(
            parse_from(format!("animatrwr {args} --graphics ultra").split_whitespace()).is_err()
        );
    }
}
