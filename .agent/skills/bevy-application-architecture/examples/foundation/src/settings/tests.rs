use super::*;
use std::{error::Error, fs};
use tempfile::tempdir;

fn speed(value: u16) -> Speed {
    Speed::new(value.into()).unwrap()
}

#[test]
fn launch_is_temporary_and_only_a_deliberate_edit_writes() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let mut settings = Settings::load(path.clone(), Some(speed(120)));
    assert_eq!(settings.speed(), speed(120));
    assert!(settings.apply());
    assert!(!path.exists());

    fs::write(&path, "rotation_speed = 90\n").unwrap();
    let mut settings = Settings::load(path.clone(), Some(speed(120)));
    settings.reset();
    assert_eq!(settings.speed(), speed(60));
    settings.cancel();
    assert_eq!(settings.speed(), speed(120));
    assert!(settings.apply());
    assert_eq!(Settings::load(path.clone(), None).speed(), speed(90));
    settings.preview(speed(180));
    assert!(settings.apply());
    assert_eq!(Settings::load(path, None).speed(), speed(180));
}

#[test]
fn edit_preserves_comments_and_reset_removes_only_the_owned_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let extra = "# Personal note\nother = 3 # leave this alone\n";
    fs::write(&path, format!("{extra}rotation_speed = 75 # tuned\n")).unwrap();
    let mut settings = Settings::load(path.clone(), None);
    settings.preview(speed(90));
    assert!(settings.apply());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{extra}rotation_speed = 90 # tuned\n")
    );
    settings.reset();
    assert!(settings.apply());
    assert_eq!(fs::read_to_string(&path).unwrap(), extra);
    assert_eq!(Settings::load(path, None).speed(), speed(60));
}

#[test]
fn invalid_files_are_never_overwritten() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    for raw in [
        "[broken",
        "rotation_speed = 361",
        "rotation_speed = nan",
        "rotation_speed = 'slow'",
    ] {
        fs::write(&path, raw).unwrap();
        let mut settings = Settings::load(path.clone(), None);
        assert_eq!(settings.speed(), speed(60));
        if raw == "[broken" {
            assert!(settings.problem().unwrap().source().is_some());
        } else {
            assert!(matches!(settings.problem(), Some(Problem::Invalid(_))));
        }
        settings.preview(speed(120));
        assert!(!settings.apply());
        assert_eq!(settings.speed(), speed(120));
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    }
}

#[test]
fn conflict_preserves_the_external_edit_and_draft() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "rotation_speed = 70").unwrap();
    let mut settings = Settings::load(path.clone(), None);
    settings.preview(speed(150));
    fs::write(&path, "rotation_speed = 80").unwrap();
    assert!(!settings.apply());
    assert!(matches!(settings.problem(), Some(Problem::Changed(_))));
    assert_eq!(settings.speed(), speed(150));
    assert_eq!(fs::read_to_string(&path).unwrap(), "rotation_speed = 80");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn failed_write_keeps_a_retryable_draft_and_its_cause() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("missing/settings.toml");
    let mut settings = Settings::load(path.clone(), None);
    settings.preview(speed(90));
    assert!(!settings.apply());
    assert!(matches!(settings.problem(), Some(Problem::Write { .. })));
    assert!(
        settings
            .problem()
            .unwrap()
            .source()
            .unwrap()
            .is::<std::io::Error>()
    );
    assert_eq!(settings.speed(), speed(90));
    fs::create_dir(path.parent().unwrap()).unwrap();
    assert!(settings.apply());
    assert!(settings.problem().is_none());
    assert_eq!(Settings::load(path, None).speed(), speed(90));
}
