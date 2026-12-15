//! Synthetic package layout shared by the catalogue integration tests.
use std::{fs, path::PathBuf};

pub const MODEL: &str = r#"<model>
    <voxels><voxel x="0" y="0" z="0" r="1" g="0" b="0"/></voxels>
    <skeletonVoxelBindings><group constraintIndex="0"><voxel index="0"/></group></skeletonVoxelBindings>
    <skeleton>
        <particle id="0" x="0" y="0" z="0"/>
        <particle id="1" x="0" y="1" z="0"/>
        <stick a="0" b="1"/>
    </skeleton>
</model>"#;

pub struct PackageTree {
    _temp: tempfile::TempDir,
    pub primary: PathBuf,
    pub install: PathBuf,
    pub workshop: PathBuf,
    pub manual: PathBuf,
}

impl PackageTree {
    #[expect(
        clippy::unwrap_used,
        reason = "Fixture setup failures must fail the calling test"
    )]
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let primary = temp.path().join("Steam");
        let secondary = temp.path().join("Second Library");
        let install = primary.join("steamapps/common/RunningWithRifles");
        let workshop = secondary.join("steamapps/workshop/content/270150");
        let manual = temp.path().join("Local mods");
        let write = |path: PathBuf, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let escaped = |path: &std::path::Path| path.to_str().unwrap().replace('\\', r"\\");
        write(
            primary.join("steamapps/libraryfolders.vdf"),
            &format!(
                r#""libraryfolders" {{
                    "0" {{ "path" "{}" "apps" {{ "270150" "12345" }} }}
                    "1" {{ "path" "{}" "apps" {{ }} }}
                }}"#,
                escaped(&primary),
                escaped(&secondary)
            ),
        );
        write(
            primary.join("steamapps/appmanifest_270150.acf"),
            r#""AppState" { "installdir" "RunningWithRifles" }"#,
        );

        let packages = install.join("media/packages");
        write(packages.join("vanilla/models/agent.xml"), MODEL);
        write(packages.join("vanilla/models/nested/scout.xml"), MODEL);
        write(
            packages.join("vanilla/models/soldier_animations.xml"),
            super::CLIPS,
        );
        // A variant with no config or local library shadows a vanilla stem.
        write(packages.join("vanilla.winter/models/agent.xml"), MODEL);

        let item = workshop.join("101/media/packages");
        write(item.join("expedition/models/agent.xml"), MODEL);
        write(
            item.join("expedition/models/soldier_animations.xml"),
            &super::CLIPS.replace("running", "march"),
        );
        write(item.join("terrain/maps/example.xml"), "<map/>");
        write(manual.join("scratch/models/a/agent.xml"), MODEL);
        write(manual.join("scratch/models/b/Agent.xml"), MODEL);
        write(
            manual.join("scratch/models/soldier_animations.xml"),
            super::CLIPS,
        );
        Self {
            _temp: temp,
            primary,
            install,
            workshop,
            manual,
        }
    }
}
