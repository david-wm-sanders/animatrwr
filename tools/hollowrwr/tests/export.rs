#![cfg(test)]
use rwr_data::Model;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const FIXTURE: &str = include_str!("fixtures/shift.xml");

fn export(dir: &Path, dest: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hollowrwr"))
        .current_dir(dir)
        .args(["source.xml", "--output", dest])
        .args(args)
        .output()
        .unwrap()
}

fn skeleton(text: &str) -> &str {
    text.split_once("<skeleton>")
        .unwrap()
        .1
        .split_once("</skeleton>")
        .unwrap()
        .0
}

#[test]
fn faces_remaps_all_groups_and_preserves_untouched_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let xml = format!(
        "\u{feff}{}",
        FIXTURE
            .replace("index=\"8\" />", "index = '8'></voxel>")
            .replace("<skeleton>", "<skeleton><!-- untouched -->")
            .replace("index=\"1\" />", "index=\"1\" /><voxel index=\"1\" />")
    );
    fs::write(path.join("source.xml"), &xml).unwrap();
    let output = export(path, "copy.xml", &["--method", "faces"]);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("gaps"));
    let copy = fs::read_to_string(path.join("copy.xml")).unwrap();
    assert!(copy.starts_with('\u{feff}'));
    assert_eq!(skeleton(&xml), skeleton(&copy));
    assert!(copy.contains("index = '7'></voxel>"));
    assert!(copy.contains("<notes><![CDATA[Keep <this> untouched.]]></notes>"));
    assert!(copy.contains("author=\"A &amp; B\""));
    let parsed = Model::from_xml(&copy).unwrap();
    assert_eq!(parsed.voxels.len(), 10);
    assert_eq!(parsed.voxels[1].x, 1);
    let refs: Vec<Vec<_>> = parsed
        .groups
        .iter()
        .map(|g| g.voxel_refs.iter().map(|r| r.index).collect())
        .collect();
    assert_eq!(refs, [vec![0, 1, 2, 3, 4, 5], vec![6, 7, 7, 8], vec![8]]);
    assert_eq!(parsed.first_bindings[8..], [Some(1), None]);
    assert_eq!(fs::read_to_string(path.join("source.xml")).unwrap(), xml);
}

#[test]
fn default_removes_the_cube_centre_and_preserves_emptied_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    // Fill in the cross's edges and corners with the same stick. Its centre
    // is also the only member of a second group attached to that stick.
    let mut voxels = String::new();
    let mut refs = String::new();
    let mut i = 11;
    for x in -1_i32..=1 {
        for y in -1_i32..=1 {
            for z in -1_i32..=1 {
                if x.abs() + y.abs() + z.abs() >= 2 {
                    use std::fmt::Write;
                    write!(
                        voxels,
                        r#"<voxel x="{x}" y="{y}" z="{z}" r="1" g="0" b="0"/>"#
                    )
                    .unwrap();
                    write!(refs, r#"<voxel index="{i}"/>"#).unwrap();
                    i += 1;
                }
            }
        }
    }
    let xml = FIXTURE
        .replace("</voxels>", &format!("{voxels}</voxels>"))
        .replacen("</group>", &format!("{refs}</group>"), 1)
        .replace(
            "</skeletonVoxelBindings>",
            r#"<group constraintIndex="0"><voxel index="1"/></group></skeletonVoxelBindings>"#,
        );
    fs::write(path.join("source.xml"), &xml).unwrap();
    let output = export(path, "copy.xml", &[]);
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("neighbours: removed 1"));
    let copy = fs::read_to_string(path.join("copy.xml")).unwrap();
    assert_eq!(skeleton(&xml), skeleton(&copy));
    let model = Model::from_xml(&copy).unwrap();
    assert_eq!(model.voxels.len(), 30);
    assert_eq!(model.groups[0].voxel_refs.last().unwrap().index, 29);
    assert!(model.groups[3].voxel_refs.is_empty());
}

#[test]
fn no_removals_produce_a_byte_identical_copy() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("source.xml"), FIXTURE).unwrap();
    let output = export(dir.path(), "copy.xml", &["--method", "neighbours"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read_to_string(dir.path().join("copy.xml")).unwrap(),
        FIXTURE
    );
}

#[test]
fn existing_files_and_aliases_are_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("source.xml"), FIXTURE).unwrap();
    fs::hard_link(path.join("source.xml"), path.join("alias.xml")).unwrap();
    fs::write(path.join("occupied.xml"), "original").unwrap();
    for dest in [
        "source.xml",
        "alias.xml",
        "occupied.xml",
        "missing/copy.xml",
    ] {
        let output = export(path, dest, &["--method", "faces"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        let reason = if dest == "missing/copy.xml" {
            "cannot create temporary file"
        } else {
            "destination already exists"
        };
        assert!(
            stderr.contains(&format!("cannot export {dest}: {reason}")),
            "{stderr}"
        );
        assert_eq!(stderr.matches(reason).count(), 1);
        assert_eq!(
            fs::read_to_string(path.join("source.xml")).unwrap(),
            FIXTURE
        );
        assert_eq!(
            fs::read_to_string(path.join("occupied.xml")).unwrap(),
            "original"
        );
        assert_eq!(fs::read_dir(path).unwrap().count(), 3);
    }
}

#[test]
fn malformed_and_unsupported_inputs_leave_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    for xml in [
        FIXTURE.replace("</model>", ""),
        FIXTURE.replace("index=\"2\"", "index=\"1234\""),
        FIXTURE.replace("</model>", "<selection voxel=\"8\"/></model>"),
        FIXTURE.replace("<voxels>", "//voxels 2-6 - tail\n<voxels>"),
        FIXTURE.replace("id=\"30\"", "id=\"30\" voxelIndex=\"3\""),
        FIXTURE.replace("index=\"1\" />", "index=\"1\"><extra/></voxel>"),
    ] {
        fs::write(path.join("source.xml"), &xml).unwrap();
        let output = export(path, "copy.xml", &["--method", "faces"]);
        assert!(!output.status.success(), "{output:?}");
        assert_eq!(fs::read_dir(path).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(path.join("source.xml")).unwrap(), xml);
    }
}
