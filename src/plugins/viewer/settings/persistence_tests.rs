use super::{Edit::*, *};
use std::path::Path;
mod appearance;

fn load(path: &Path) -> ViewerSettings {
    ViewerSettings::load(true, || Some(path.to_owned())).unwrap()
}

fn unsynced() -> SettingsEdits {
    SettingsEdits {
        vsync: Set(false),
        ..SettingsEdits::default()
    }
}

fn distances(hidden: f32, opaque: f32) -> Edit<VoxelCameraFadeRange> {
    Set(VoxelCameraFadeRange::new(hidden, opaque).unwrap())
}

#[test]
fn playback_edits_preserve_comments_and_inherit_untouched_fields() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let old = "[playback]\nspeed_percent = 10 # slow\nfuture = 42\n";
    fs::write(&path, old).unwrap();
    let mut settings = load(&path);
    assert_eq!(settings.saved.playback.speed_percent, 10.);
    let mut edits = SettingsEdits::default();
    edits.playback[PlaybackSlider::Speed as usize] = Set(300.);
    edits.playback[PlaybackSlider::Transition as usize] = Set(2.);
    settings.apply(edits).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("speed_percent = 300 # slow"));
    assert!(!text.contains("looping") && !text.contains("start_paused"));
    let mut settings = load(&path);
    assert_eq!(settings.pinned().playback, edits.playback);
    edits.playback[PlaybackSlider::Speed as usize] = Reset;
    settings.apply(edits).unwrap();
    assert_eq!(settings.saved.playback.speed_percent, 100.);
    assert_eq!(settings.saved.playback.transition_seconds, 2.);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("# slow") && text.contains("future = 42"));
}

#[test]
fn camera_rates_inherit_independently_and_preserve_notes() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let old = "schema_version = 1\n[camera]\nnear_camera_fade = true # keep\n";
    fs::write(&path, old).unwrap();
    let mut settings = load(&path);
    assert_eq!(settings.saved.movement, CameraTuning::default());
    assert!(!settings.apply(SettingsEdits::default()).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), old);

    fs::write(&path, format!("{old}walk_percent = 100 # grid\n")).unwrap();
    let mut settings = load(&path);
    let mut edits = SettingsEdits {
        invert_drag_y: Set(true),
        ..Default::default()
    };
    edits.speeds[CameraSpeed::Walk as usize] = Set(135.);
    edits.speeds[CameraSpeed::Shift as usize] = Set(2.25);
    settings.apply(edits).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("walk_percent = 135 # grid"));
    assert!(!text.contains("zoom_percent"));
    let mut settings = load(&path);
    assert_eq!(
        settings.saved.movement,
        CameraTuning {
            walk_percent: 135.,
            shift_multiplier: 2.25,
            invert_drag_y: true,
            ..Default::default()
        }
    );
    assert_eq!(settings.pinned().speeds, edits.speeds);
    edits.reset_camera();
    settings.apply(edits).unwrap();
    assert_eq!(load(&path).saved, settings.defaults);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("# grid") && text.contains("# keep"));

    for bad in [
        "zoom_percent = 0",
        "orbit_percent = 301",
        "wheel_percent = nan",
        "drag_percent = inf",
        "walk_percent = -10",
        "shift_multiplier = 0.75",
        "shift_multiplier = 9",
        "invert_drag_y = 1",
    ] {
        fs::write(&path, format!("{old}{bad}")).unwrap();
        assert!(
            matches!(load(&path).source, SettingsSource::Blocked(_)),
            "{bad}"
        );
    }
}

#[test]
fn display_upgrades_are_sparse_and_preserve_window_notes() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.toml");
    let old = "schema_version = 1\n[display]\nvsync = false # keep\n";
    fs::write(&path, old).unwrap();
    let mut settings = load(&path);
    assert!(settings.saved.fullscreen);
    assert_eq!(settings.saved.window_size, [1280, 720]);
    assert_eq!(settings.saved.graphics, GraphicsProfile::Auto);
    assert!(!settings.apply(SettingsEdits::default()).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    fs::write(
        &path,
        format!("{old}window_size = [1_280, # width\n720] # keep size\n"),
    )
    .unwrap();
    let mut settings = load(&path);
    settings
        .apply(SettingsEdits {
            graphics: Set(GraphicsProfile::High),
            window_size: Set([1280, 800]),
            fullscreen: Set(false),
            ..SettingsEdits::default()
        })
        .unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("window_size = [1_280, # width\n800] # keep size"));
    assert!(saved.contains("vsync = false # keep"));
    let mut reset = SettingsEdits::default();
    reset.reset_display();
    settings.apply(reset).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("# width") && text.contains("# keep size"));
    assert_eq!(load(&path).saved, settings.defaults);
    for invalid in [
        "window_size = [0,720]",
        "window_size = [1]",
        "graphics = 'bogus'",
    ] {
        fs::write(&path, format!("[display]\n{invalid}")).unwrap();
        assert!(matches!(load(&path).source, SettingsSource::Blocked(_)));
    }
}

#[test]
fn first_apply_is_sparse_and_only_requested_values_are_pinned() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("animatrwr/settings.toml");
    let mut settings = load(&path);
    assert!(!settings.apply(SettingsEdits::default()).unwrap());
    assert!(!settings.apply(SettingsEdits::reset_all()).unwrap());
    assert!(!path.parent().unwrap().exists());
    assert!(settings.apply(unsynced()).unwrap());
    let first = fs::read_to_string(&path).unwrap();
    assert!(first.contains("# Synchronise rendering"));
    assert!(first.contains("schema_version = 1"));
    assert!(first.contains("\nvsync = false"));
    assert!(first.contains("\n# near_camera_fade = false"));
    assert!(first.contains("\n# fade_range = [15.0, 30.0]"));
    assert!(first.contains("\n# language = \"system\""));
    assert!(!settings.apply(unsynced()).unwrap());
    let mut restarted = load(&path);
    assert!(!restarted.saved.vsync);
    assert_eq!(restarted.saved, settings.saved);

    let upgraded = DEFAULTS
        .replace("near_camera_fade = false", "near_camera_fade = true")
        .replace("language = \"system\"", "language = \"en-GB\"");
    let upgrade = |text: &str| overlay(toml::from_str(&upgraded).unwrap(), text).unwrap();
    assert!(upgrade(&first).near_camera_fade);
    assert!(upgrade(&first).language.is_some());
    let pinned = SettingsEdits {
        near_camera_fade: Set(false),
        language: Set(None),
        ..SettingsEdits::default()
    };
    assert!(restarted.apply(pinned).unwrap());
    let second = fs::read_to_string(&path).unwrap();
    assert!(!upgrade(&second).near_camera_fade);
    assert_eq!(upgrade(&second).language, None);
    assert!(restarted.apply(SettingsEdits::reset_all()).unwrap());
    assert_eq!(load(&path).saved, settings.defaults);
    assert!(upgrade(&fs::read_to_string(&path).unwrap()).near_camera_fade);
}

#[test]
fn preserve_notes_and_unknown_fields_across_repeated_edit_reset_cycles() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.toml");
    let fixture = "# my profile\n[display] # monitor\nvsync   = true  # pinned\n[camera]\nnear_camera_fade = true\nfade_range = [\n  12, # feet\n  2.8e1,\n] # cap\nfuture = 123\n[other]\nkey = 'untouched'\n";
    for text in [
        fixture.to_owned(),
        fixture.replace('\n', "\r\n"),
        fixture.replace("monitor\n", "monitor\r\n"),
    ] {
        fs::write(&path, &text).unwrap();
        let mut settings = load(&path);
        let edits = SettingsEdits {
            fade_range: distances(8.5, 28.),
            ..unsynced()
        };
        settings.apply(edits).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            text.replace("12,", "8.5,")
                .replace("= true  #", "= false  #")
        );
        let mut camera = SettingsEdits::default();
        camera.reset_camera();
        settings.apply(camera).unwrap();
        assert!(!settings.saved.vsync);
        assert_eq!(settings.saved.fade_range, settings.defaults.fade_range);
        assert!(!settings.saved.near_camera_fade);
        settings
            .apply(SettingsEdits {
                vsync: Reset,
                ..SettingsEdits::default()
            })
            .unwrap();
        let reset = fs::read_to_string(&path).unwrap();
        let expected = "# my profile\n[display] # monitor\n# pinned\n[camera]\n# feet\n# cap\nfuture = 123\n[other]\nkey = 'untouched'\n";
        let expected = if text.starts_with("# my profile\r\n") {
            expected.replace('\n', "\r\n")
        } else if text.contains("monitor\r\n") {
            expected.replace("monitor\n", "monitor\r\n")
        } else {
            expected.to_owned()
        };
        assert_eq!(reset, expected);
        for _ in 0..3 {
            settings.apply(edits).unwrap();
            settings.apply(SettingsEdits::reset_all()).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), reset);
        }
    }
}

#[test]
fn unknown_retired_and_renamed_keys_survive_without_migration_by_guesswork() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.toml");
    let old = "schema_version = 1\n[display]\nold_sync = false # former name\nretired = 42\n";
    fs::write(&path, old).unwrap();
    let mut settings = load(&path);
    assert!(settings.saved.vsync);
    settings
        .apply(SettingsEdits {
            language: Set(Some("en-GB".parse().unwrap())),
            ..unsynced()
        })
        .unwrap();
    assert_eq!(load(&path).saved.language, Some("en-GB".parse().unwrap()));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("old_sync = false # former name\nretired = 42\n"));
    assert!(text.contains("[interface]\nlanguage = \"en-GB\""));
    assert!(!load(&path).saved.vsync);
    fs::write(
        &path,
        text.replace("schema_version = 1", "schema_version = 2"),
    )
    .unwrap();
    let newer = fs::read(&path).unwrap();
    let mut blocked = load(&path);
    assert!(matches!(
        blocked.apply(SettingsEdits::reset_all()),
        Err(SaveError::Blocked)
    ));
    assert_eq!(fs::read(&path).unwrap(), newer);
}

#[test]
fn dotted_keys_and_inline_tables_allow_value_edits_but_refuse_ambiguous_changes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.toml");
    let original =
        "display.vsync = true # monitor\ncamera = { near_camera_fade = false, other = 2 }\n";
    fs::write(&path, original).unwrap();
    let mut settings = load(&path);
    settings
        .apply(SettingsEdits {
            near_camera_fade: Set(true),
            ..unsynced()
        })
        .unwrap();
    settings
        .apply(SettingsEdits {
            vsync: Reset,
            ..SettingsEdits::default()
        })
        .unwrap();
    let edited = "# monitor\ncamera = { near_camera_fade = true, other = 2 }\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    for edit in [
        SettingsEdits::reset_all(),
        SettingsEdits {
            fade_range: distances(1., 2.),
            ..SettingsEdits::default()
        },
    ] {
        assert!(matches!(settings.apply(edit), Err(SaveError::Invalid(_))));
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    }
}

#[test]
fn disabled_invalid_and_out_of_range_drafts_cannot_write() {
    let mut disabled = ViewerSettings::load(false, || panic!("disabled")).unwrap();
    assert!(matches!(
        disabled.apply(unsynced()),
        Err(SaveError::Disabled)
    ));
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("animatrwr/settings.toml");
    let mut settings = load(&path);
    let invalid = SettingsEdits {
        fade_range: distances(2., 42.),
        ..unsynced()
    };
    assert!(matches!(
        settings.apply(invalid),
        Err(SaveError::Invalid(_))
    ));
    assert!(!path.parent().unwrap().exists());
    assert_eq!(settings.saved, settings.defaults);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "[broken").unwrap();
    assert!(matches!(
        load(&path).apply(unsynced()),
        Err(SaveError::Blocked)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "[broken");
}

#[test]
fn external_creation_edits_and_removal_prevent_stale_saves() {
    // Re-run this test in another process to exercise a first-save race
    // without depending on a platform-specific shell or installed editor.
    const CHILD: &str = "ANIMATRWR_TEST_CREATE_SETTINGS";
    if let Some(file) = std::env::var_os(CHILD) {
        let path = Path::new(&file);
        assert!(!path.exists());
        assert!(load(path).apply(unsynced()).unwrap());
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.toml");
    let mut b = load(&path);
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("external_creation_edits_and_removal_prevent_stale_saves")
        .env(CHILD, &path)
        .output()
        .unwrap();
    assert!(child.status.success(), "{child:?}");
    let first = fs::read_to_string(&path).unwrap();
    eprintln!("First Apply in a second viewer process:\n{first}");
    let mut a = load(&path);
    assert!(matches!(b.apply(unsynced()), Err(SaveError::Changed(_))));
    assert_eq!(b.saved, b.defaults);
    let outside = format!("{first}# external edit\n");
    fs::write(&path, &outside).unwrap();
    assert!(matches!(
        a.apply(SettingsEdits::reset_all()),
        Err(SaveError::Changed(_))
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), outside);
    fs::remove_file(&path).unwrap();
    assert!(matches!(
        a.apply(SettingsEdits::reset_all()),
        Err(SaveError::Changed(_))
    ));
    assert!(!path.exists());
    assert!(!a.saved.vsync);
}

#[test]
fn read_only_and_locked_destinations_can_be_retried_without_losing_saved_state() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.toml");
    let old = "[display]\nvsync = true\n";
    fs::write(&path, old).unwrap();
    let perms = path.metadata().unwrap().permissions();
    let mut read_only = perms.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&path, read_only).unwrap();
    let mut settings = load(&path);
    assert!(matches!(
        settings.apply(unsynced()),
        Err(SaveError::Write { .. })
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    fs::set_permissions(&path, perms).unwrap();
    let lock = fs::File::options()
        .write(true)
        .open(path.with_extension("toml.lock"))
        .unwrap();
    lock.lock().unwrap();
    assert!(matches!(
        settings.apply(unsynced()),
        Err(SaveError::Write { .. })
    ));
    assert!(settings.saved.vsync);
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    drop(lock);
    assert!(settings.apply(unsynced()).unwrap());
    assert!(!load(&path).saved.vsync);
}
