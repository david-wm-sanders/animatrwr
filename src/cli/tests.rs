use super::{Command, CommandLine, Request, packages::Packages, parse_from, render::Render};
use crate::{ViewerMode, ViewerRequest};
use animatrwr::plugins::photographrwr::{Sampling, SkeletonMode};
use animatrwr::plugins::viewer::{
    AnimationViewer, BenchmarkPreset, LabBenchPlugin, PartialGrid, ShowRotationCycle,
    ViewerLanguage, ViewerStartup,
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
    let Request::Viewer(request) =
        parse_from(std::iter::once("animatrwr").chain(args.split_whitespace())).unwrap()
    else {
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
    for command in [
        "shot costume_panda -o panda.png",
        "sequence costume_panda -o frames",
        "catalogue -o photos",
    ] {
        let args = format!("animatrwr render {command} --graphics high");
        let err = parse_from(args.split_whitespace()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::ArgumentConflict);
        assert!(
            err.to_string()
                .contains("High is available in view and benchmark only")
        );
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
                near_camera_fade: false,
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
                near_camera_fade: false,
            }
        );
    }
}

#[test]
fn near_camera_fade_is_an_interactive_compute_option() {
    for mode in ["medium", "medium --submission indirect", "high"] {
        let request = viewer(&format!("view --near-camera-fade --graphics {mode}"));
        assert!(matches!(
            request.mode,
            ViewerMode::Interactive {
                near_camera_fade: true,
                ..
            }
        ));
    }
    for args in [
        "view",
        "view --graphics low",
        "view --graphics medium --submission gpu-indirect",
        "benchmark",
        "render shot",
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
        let window = crate::viewer_window(request.mode);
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
    parse_from(args.chain(["-o".into(), output.as_os_str().to_owned()]))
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
    ] {
        let command = format!("animatrwr {args}");
        if cfg!(feature = "compute-rasterisation") {
            let request = viewer(args);
            assert!(request.ultra);
            assert_eq!(request.requested, ("ultra", "auto"));
            assert_eq!(
                request.preferences.path(),
                bevy_voxel_anim::VoxelPath::ComputeDirect
            );
            assert!(!request.preferences.compacts_voxels());
        } else {
            assert!(
                parse_from(command.split_whitespace())
                    .unwrap_err()
                    .to_string()
                    .contains("--features compute-rasterisation")
            );
        }
    }
    for args in [
        "view --submission direct",
        "view --submission indirect",
        "benchmark --headless",
        "benchmark --submission gpu-indirect",
        "render shot soldier_agent_female -o a.png",
        "packages list",
    ] {
        assert!(
            parse_from(format!("animatrwr {args} --graphics ultra").split_whitespace()).is_err()
        );
    }
}
