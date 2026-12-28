//! Exercise the installed binary's package-only paths without a Steam installation or GPU.
use std::{fs, path::Path, process::Command};

const MODEL: &str = r#"<model>
    <voxels><voxel x="0" y="0" z="0" r="1" g="0" b="0"/></voxels>
    <skeletonVoxelBindings><group constraintIndex="0"><voxel index="0"/></group></skeletonVoxelBindings>
    <skeleton><particle id="0" x="0" y="0" z="0"/><particle id="1" x="0" y="1" z="0"/>
    <stick a="0" b="1"/></skeleton></model>"#;

const CLIPS: &str = r#"<animations><animation comment="still" end="1" loop="1">
    <frame time="0"><position x="0" y="0" z="0"/><position x="0" y="1" z="0"/></frame>
    </animation></animations>"#;

#[expect(
    clippy::unwrap_used,
    reason = "Fixture creation, CLI execution and valid UTF-8 output are required by the tests"
)]
fn write(root: &Path, path: &str, xml: &str) {
    let file = root.join("media/packages").join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, xml).unwrap();
}

#[expect(
    clippy::unwrap_used,
    reason = "Fixture creation, CLI execution and valid UTF-8 output are required by the tests"
)]
fn run(root: &Path, args: &[&str], code: i32) -> (String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_animatrwr"))
        .current_dir(root)
        .arg("--rwr-dir")
        .arg(root)
        .args(args)
        .env("WGPU_BACKEND", "invalid")
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}\n{stdout}\n{stderr}"
    );
    (stdout, stderr)
}

#[test]
fn invalid_combinations_exit_before_discovery() {
    let temp = tempfile::tempdir().unwrap();
    for args in [
        "packages list check-all",
        "packages list --package vanilla",
        "packages list --animations-from vanilla",
        "packages list agent",
        "packages check-all --preset standard",
        "packages check",
        "--animations-from vanilla",
        "packages check-all --package vanilla",
        "packages check-all --animations-from vanilla",
        "packages check vanilla benchmark",
        "packages list render shot agent -o agent.png",
        "packages list --asset-root malformed",
        "render shot agent --joint-markers -o agent.png",
        "render sequence agent --fps 0 -o frames",
        "render catalogue -o images --padding 50",
        "render shot agent -o agent.jpg",
    ] {
        let (_, stderr) = run(temp.path(), &args.split_whitespace().collect::<Vec<_>>(), 2);
        assert!(
            stderr.contains("error:") && !stderr.contains("[discovery]"),
            "{stderr}"
        );
    }
}

#[test]
fn retired_flags_and_sampling_conflicts_suggest_the_new_commands() {
    let temp = tempfile::tempdir().unwrap();
    for (args, hint) in [
        ("--benchmark", "animatrwr benchmark"),
        ("--list-packages", "animatrwr packages list"),
        ("--check-package", "animatrwr packages check"),
        ("--check-all-packages", "animatrwr packages check-all"),
        ("--render --model agent -o agent.png", "animatrwr render"),
        (
            "render shot agent --sticks-only -o rig.png",
            "--skeleton only",
        ),
        ("lab --sticks", "--skeleton overlay"),
        (
            "render shot agent --width 640 -o a.png",
            "--size WIDTHxHEIGHT",
        ),
        (
            "render catalogue --height 480 -o frames",
            "--size WIDTHxHEIGHT",
        ),
        ("render sequence agent --time 0 -o frames", "render shot"),
    ] {
        let (out, err) = run(temp.path(), &args.split_whitespace().collect::<Vec<_>>(), 2);
        assert!(out.is_empty() && err.contains(hint), "{args}: {out}{err}");
        assert!(!err.contains("a similar argument exists"), "{args}: {err}");
        assert!(
            !err.lines()
                .any(|line| line.starts_with("Usage:") && line.ends_with(" --help")),
            "{args}: {err}"
        );
    }
    let (_, typo) = run(temp.path(), &["rendr"], 2);
    assert!(typo.contains("'render'"), "{typo}");
}

#[test]
fn unusable_selections_fail_before_window_or_gpu_setup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "winter/models/agent.xml", MODEL);
    for args in [
        // Exercise embedded startup from a separate working directory without
        // consulting the developer's OS preferences folder.
        "--no-settings --package game/winter",
        "benchmark --package game/winter",
        "render shot agent --package game/winter -o never.png --overwrite",
    ] {
        let (_, err) = run(root, &args.split_whitespace().collect::<Vec<_>>(), 1);
        assert!(
            err.contains("game/winter") && err.contains("--animations-from"),
            "{err}"
        );
    }
}

#[test]
fn inventory_uses_metadata_and_reports_named_and_workshop_roots() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "base/package_config.xml",
        r#"<package name="A &amp; B"/>"#,
    );
    write(root, "base/models/broken.xml", "<model><skeleton><stick>");
    // A broken display label must leave the folder key and fallback name usable.
    write(
        root,
        "maps/package_config.xml",
        r#"<package name="unfinished"#,
    );
    write(root, "maps/maps/example.xml", "<map/>");
    let workshop = root.join("Workshop");
    write(
        &workshop.join("42"),
        "mod/models/soldier_animations.xml",
        CLIPS,
    );
    let manual = root.join("Custom = Packages");
    fs::create_dir_all(manual.join("scratch/models")).unwrap();
    #[cfg(windows)]
    let _locked = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join("media/packages/base/models/broken.xml"))
            .unwrap()
    };
    let (out, err) = run(
        root,
        &[
            "packages",
            "list",
            "--workshop-dir",
            workshop.to_str().unwrap(),
            "--asset-root",
            &format!("extra={}", manual.display()),
        ],
        0,
    );
    assert!(out.contains("game/base\tGame\tA & B\tyes\tno"), "{out}");
    assert!(out.contains("game/maps\tGame\tmaps\tno\tno"));
    assert!(out.contains("workshop/42/mod\tWorkshop 42\tmod\tyes\tyes"));
    assert!(out.contains("extra/scratch"));
    assert!(!out.contains("candidates") && !err.contains("Model scan"));
}

#[test]
fn vanilla_placeholder_is_reported_as_skipped_without_rejecting_the_package() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "vanilla/models/agent.xml", MODEL);
    write(root, "vanilla/models/soldier_animations.xml", CLIPS);
    write(root, "vanilla/models/soldier_invisible.xml", MODEL);

    let (out, err) = run(root, &["packages", "check", "game/vanilla"], 0);
    assert!(
        out.contains("1 candidates, 1 accepted, 0 rejected"),
        "{out}"
    );
    assert!(
        err.contains("Skipping invisible placeholder") && err.contains("soldier_invisible.xml")
    );
}

#[test]
fn checks_require_a_pair_but_batch_skips_empty_and_library_only_packages() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "winter/models/agent.xml", MODEL);
    write(root, "library/soldier_animations.xml", CLIPS);
    let (_, err) = run(root, &["packages", "check", "winter"], 1);
    assert!(err.contains("--animations-from"));
    let (_, err) = run(root, &["packages", "check", "library"], 1);
    assert!(err.contains("No character"));
    let (out, _) = run(
        root,
        &[
            "packages",
            "check",
            "winter",
            "--animations-from",
            "library",
        ],
        0,
    );
    assert!(out.contains("game/library (explicit)") && out.contains("1 accepted"));
    let (out, _) = run(root, &["packages", "check-all"], 0);
    assert!(out.contains("1 library required, 1 no character models"));
}

#[test]
fn package_rejections_identify_each_file_and_its_cause() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "pilot/models/soldier_animations.xml", CLIPS);
    write(root, "pilot/models/valid.xml", MODEL);
    for (name, xml) in [
        ("broken", MODEL.replace("</model>", "</wrong>")),
        ("binding", MODEL.replace(r#"index="0""#, r#"index="9""#)),
        (
            "outside",
            MODEL.replace(r#"<voxel x="0""#, r#"<voxel x="256""#),
        ),
    ] {
        write(root, &format!("pilot/models/{name}.xml"), &xml);
    }

    let (out, err) = run(root, &["packages", "check", "game/pilot"], 1);
    assert!(!err.contains("<input>"), "{err}");
    assert_eq!(err.matches("game/pilot: rejected ").count(), 3, "{err}");
    assert!(
        out.contains("4 candidates, 1 accepted, 3 rejected"),
        "{out}"
    );
    for (name, reason) in [
        ("broken", "</wrong>"),
        ("binding", "Bone 0 references missing voxel 9 in group 0"),
        (
            "outside",
            "voxel 0 has x=256 outside the allowed range -256..=255",
        ),
    ] {
        let prefix = format!("game/pilot: rejected {name}.xml: ");
        let mut lines = err.lines().filter_map(|line| line.strip_prefix(&prefix));
        let detail = lines.next().unwrap();
        assert_eq!(detail.matches(reason).count(), 1, "{err}");
        assert!(lines.next().is_none(), "{err}");
    }
}

#[test]
fn batch_continues_past_broken_clips_and_reports_per_file_rejections() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for package in ["bad", "empty", "sizes", "timing", "partial", "valid"] {
        write(root, &format!("{package}/models/agent.xml"), MODEL);
        write(
            root,
            &format!("{package}/models/soldier_animations.xml"),
            CLIPS,
        );
    }
    write(root, "bad/models/soldier_animations.xml", "<animations>");
    write(
        root,
        "timing/models/soldier_animations.xml",
        &CLIPS.replace("time=\"0\"", "time=\"NaN\""),
    );
    write(
        root,
        "sizes/models/soldier_animations.xml",
        &CLIPS.replace(
            "</frame>",
            r#"</frame><frame time="1"><position x="0" y="0" z="0"/></frame>"#,
        ),
    );
    write(
        root,
        "empty/models/soldier_animations.xml",
        r#"<animations><animation comment="empty" end="1" loop="1"/></animations>"#,
    );
    write(
        root,
        "partial/models/broken.xml",
        "<model><skeleton><stick>",
    );
    write(
        root,
        "partial/models/unbound.xml",
        &MODEL.replace("constraintIndex=\"0\"", "constraintIndex=\"99\""),
    );
    write(
        root,
        "partial/models/mismatch.xml",
        &MODEL.replace("<stick", r#"<particle id="2" x="0" y="2" z="0"/><stick"#),
    );
    write(
        root,
        "partial/models/binding.xml",
        &MODEL.replace("index=\"0\"", "index=\"9\""),
    );
    let (out, err) = run(root, &["packages", "check", "partial"], 1);
    assert!(
        out.contains("5 candidates, 1 accepted, 4 rejected"),
        "{out}\n{err}"
    );
    for reason in [
        "broken.xml",
        "binding.xml",
        "unbound.xml",
        "no renderable voxels",
        "3 particles",
    ] {
        assert!(err.contains(reason), "{err}");
    }
    let (out, err) = run(root, &["packages", "check-all"], 1);
    assert!(
        out.contains("game/valid  Compatible")
            && out.contains("1 compatible, 1 partially compatible, 4 failed"),
        "{out}\n{err}"
    );
    assert!(err.contains("game/bad") && err.contains("game/empty"));
    assert!(err.contains("game/timing") && err.contains("game/sizes"));
}
