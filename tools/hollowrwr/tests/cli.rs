use std::{fs, process::Command};

const FIXTURE: &str = include_str!("fixtures/shift.xml");

#[test]
fn analysis_reports_both_methods_without_writing_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model with spaces.xml");
    fs::write(&path, FIXTURE).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hollowrwr"))
        .current_dir(dir.path())
        .arg(&path)
        .arg("--analyse")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("11 voxels, 8 eligible"));
    assert!(stdout.contains("1 unbound, 1 with conflicting bindings, 1 non-opaque"));
    assert!(stdout.contains("neighbours: would remove 0 (0.00% of input), 11 remaining"));
    assert!(stdout.contains("faces: would remove 1 (9.09% of input), 10 remaining"));
    assert_eq!(fs::read_to_string(&path).unwrap(), FIXTURE);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn malformed_xml_reports_the_operation_and_cause_once() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("broken.xml"),
        "<model><voxels></wrong></model>",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hollowrwr"))
        .current_dir(dir.path())
        .args(["broken.xml", "--analyse"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.lines().count(), 1);
    assert!(
        stderr.starts_with("hollowrwr: broken.xml: cannot parse model: "),
        "{stderr}"
    );
    assert_eq!(stderr.matches("ill-formed document").count(), 1, "{stderr}");
    assert_eq!(stderr.matches("</wrong>").count(), 1, "{stderr}");
}

#[test]
fn bad_reference_reports_the_file_and_voxel_on_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.xml");
    fs::write(&path, FIXTURE.replace("index=\"8\"", "index=\"99\"")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hollowrwr"))
        .arg("--analyse")
        .arg(&path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("broken.xml"));
    assert!(stderr.contains("missing voxel 99 in group 1"));
}

#[test]
fn analysis_requires_explicit_selection_and_rejects_export_options() {
    for args in [
        &["tests/fixtures/shift.xml"][..],
        &["tests/fixtures/shift.xml", "--analyse", "--method", "faces"],
        &[
            "tests/fixtures/shift.xml",
            "--output",
            "out.xml",
            "--method",
            "invalid",
        ],
        &[
            "tests/fixtures/shift.xml",
            "--analyse",
            "--output",
            "out.xml",
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_hollowrwr"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}
